//! HID++ 2.0 transport for Logitech receivers and wired mice on Windows.
//!
//! Framing and feature numbers follow OpenMouse's `drivers/logitech/hidpp.ts`
//! (AGPL-3.0), ported to Rust. Windows exposes the vendor interface as two
//! top-level collections: usage 0x0001 carries short reports (0x10, 7 bytes),
//! usage 0x0002 long reports (0x11, 20 bytes). Every request here goes out as
//! a long report; replies and errors are read from both collections.

use hidapi::{HidApi, HidDevice};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

pub const LOGITECH_VID: u16 = 0x046d;
const SHORT_ID: u8 = 0x10;
const LONG_ID: u8 = 0x11;
const VENDOR_PAGE: u16 = 0xff00;
pub const DIRECT_INDEX: u8 = 0xff;

/// Receiver product ids that carry a G502 X PLUS / LIGHTSPEED mouse.
const RECEIVERS: &[u16] = &[0xc539, 0xc53a, 0xc53f, 0xc545, 0xc547, 0xc54d];
/// G502 X family mice when connected by cable.
const WIRED: &[u16] = &[0xc095, 0xc098, 0xc099];

pub mod feature {
    pub const ROOT: u16 = 0x0000;
    pub const FIRMWARE: u16 = 0x0003;
    pub const DEVICE_NAME: u16 = 0x0005;
    pub const UNIFIED_BATTERY: u16 = 0x1004;
    pub const REPROG_CONTROLS: u16 = 0x1b04;
    pub const EXTENDED_DPI: u16 = 0x2202;
    pub const ADJUSTABLE_DPI: u16 = 0x2201;
    pub const REPORT_RATE: u16 = 0x8060;
    pub const EXTENDED_REPORT_RATE: u16 = 0x8061;
    pub const RGB_EFFECTS: u16 = 0x8071;
    pub const PER_KEY_LIGHTING: u16 = 0x8081;
    pub const ONBOARD_PROFILES: u16 = 0x8100;
}

#[derive(Debug)]
pub enum Error {
    NotFound,
    Timeout,
    Hid(String),
    /// HID++ 2.0 error code from the device.
    Device(u8),
    Protocol(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotFound => write!(f, "not-found"),
            Error::Timeout => write!(f, "timeout"),
            Error::Hid(e) => write!(f, "hid: {e}"),
            Error::Device(code) => write!(f, "device error 0x{code:02x}"),
            Error::Protocol(e) => write!(f, "{e}"),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

impl From<hidapi::HidError> for Error {
    fn from(e: hidapi::HidError) -> Self {
        Error::Hid(e.to_string())
    }
}

pub struct Transport {
    long: HidDevice,
    rx: Receiver<Vec<u8>>,
    #[allow(dead_code)]
    notify: Option<Sender<Vec<u8>>>,
    pub index: u8,
    pub product_id: u16,
    pub wired: bool,
    sw_id: u8,
    features: std::collections::HashMap<u16, u8>,
}

impl Transport {
    /// Opens the first G502 X receiver or cable and finds the mouse's device index.
    /// `sw_id` (1..15) tags our requests so two processes can share the device.
    pub fn open(sw_id: u8, notify: Option<Sender<Vec<u8>>>) -> Result<Self> {
        let api = HidApi::new()?;
        let mut short_path = None;
        let mut long_path = None;
        let mut pid = 0u16;
        for info in api.device_list() {
            if info.vendor_id() != LOGITECH_VID || info.usage_page() != VENDOR_PAGE {
                continue;
            }
            let p = info.product_id();
            if !RECEIVERS.contains(&p) && !WIRED.contains(&p) {
                continue;
            }
            // Prefer the cable when both are present.
            if pid != 0 && pid != p && !WIRED.contains(&p) {
                continue;
            }
            if pid != p {
                short_path = None;
                long_path = None;
            }
            pid = p;
            match info.usage() {
                0x0001 => short_path = Some(info.path().to_owned()),
                0x0002 => long_path = Some(info.path().to_owned()),
                _ => {}
            }
        }
        let long_path = long_path.ok_or(Error::NotFound)?;
        let long = api.open_path(&long_path)?;
        let (tx, rx) = mpsc::channel();
        // Reader threads own their own handles; Windows HID allows shared opens.
        let reader = api.open_path(&long_path)?;
        spawn_reader(reader, tx.clone(), notify.clone());
        if let Some(p) = short_path {
            if let Ok(dev) = api.open_path(&p) {
                spawn_reader(dev, tx, notify.clone());
            }
        }
        let wired = WIRED.contains(&pid);
        let mut t = Transport {
            long,
            rx,
            notify,
            index: DIRECT_INDEX,
            product_id: pid,
            wired,
            sw_id: sw_id.clamp(1, 15),
            features: Default::default(),
        };
        t.resolve_index()?;
        Ok(t)
    }

    fn resolve_index(&mut self) -> Result<()> {
        let candidates: &[u8] = if self.wired { &[0xff, 0x00] } else { &[1, 2, 3, 4, 5, 6] };
        for &idx in candidates {
            self.index = idx;
            self.features.clear();
            match self.request_timeout(0x00, 0x00, &[0x22, 0x02], Duration::from_millis(3000)) {
                Ok(reply) if reply[4] != 0 => return Ok(()),
                // No extended DPI: HERO-era / G502 X firmware uses 0x2201.
                // Answering without either means a keyboard on a shared receiver.
                Ok(_) => {
                    if self.feature(feature::ADJUSTABLE_DPI).unwrap_or(0) != 0 {
                        return Ok(());
                    }
                    continue;
                }
                Err(Error::Timeout) | Err(Error::Device(_)) => continue,
                Err(e) => return Err(e),
            }
        }
        Err(Error::NotFound)
    }

    /// Drops queued reports (notifications go to the listener).
    pub fn pump(&mut self) {
        while let Ok(r) = self.rx.try_recv() {
            self.dispatch_unmatched(r);
        }
    }

    /// Replies meant for another process (other software id) are dropped.
    fn dispatch_unmatched(&self, _report: Vec<u8>) {}

    pub fn request(&mut self, feature_index: u8, function: u8, params: &[u8]) -> Result<Vec<u8>> {
        self.request_timeout(feature_index, function, params, Duration::from_millis(2500))
    }

    /// Sends one long request and returns the matching 20-byte reply
    /// (byte 0 = report id, 1 = device index, 2 = feature, 3 = fn|sw, 4.. = data).
    pub fn request_timeout(
        &mut self,
        feature_index: u8,
        function: u8,
        params: &[u8],
        timeout: Duration,
    ) -> Result<Vec<u8>> {
        if params.len() > 16 {
            return Err(Error::Protocol("too many parameters".into()));
        }
        self.pump();
        let mut buf = [0u8; 20];
        buf[0] = LONG_ID;
        buf[1] = self.index;
        buf[2] = feature_index;
        buf[3] = (function & 0xf0) | self.sw_id;
        buf[4..4 + params.len()].copy_from_slice(params);
        self.long.write(&buf)?;
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Error::Timeout);
            }
            let r = match self.rx.recv_timeout(left) {
                Ok(r) => r,
                Err(RecvTimeoutError::Timeout) => return Err(Error::Timeout),
                Err(RecvTimeoutError::Disconnected) => return Err(Error::Hid("reader closed".into())),
            };
            if r.len() < 7 || r[1] != self.index {
                self.dispatch_unmatched(r);
                continue;
            }
            // HID++ 2.0 error: [id, idx, 0xff, feature, fn|sw, code]
            if r[2] == 0xff && r[3] == feature_index && r[4] == buf[3] {
                return Err(Error::Device(r[5]));
            }
            // HID++ 1.0 error (receiver): [0x10, idx, 0x8f, subid, addr, code]
            if r[0] == SHORT_ID && r[2] == 0x8f && r[3] == feature_index {
                return Err(Error::Device(r[5]));
            }
            if r[2] == feature_index && r[3] == buf[3] {
                let mut out = r;
                out.resize(20, 0);
                return Ok(out);
            }
            self.dispatch_unmatched(r);
        }
    }

    /// Feature index for a feature id, 0 when absent. Cached.
    pub fn feature(&mut self, id: u16) -> Result<u8> {
        if id == feature::ROOT {
            return Ok(0);
        }
        if let Some(&i) = self.features.get(&id) {
            return Ok(i);
        }
        let reply = self.request(0x00, 0x00, &[(id >> 8) as u8, id as u8])?;
        let idx = reply[4];
        self.features.insert(id, idx);
        Ok(idx)
    }

    /// Convenience: request on a feature by id, failing when the feature is missing.
    pub fn call(&mut self, id: u16, function: u8, params: &[u8]) -> Result<Vec<u8>> {
        let idx = self.feature(id)?;
        if idx == 0 {
            return Err(Error::Protocol(format!("feature 0x{id:04x} missing")));
        }
        self.request(idx, function, params)
    }
}

/// True for unsolicited reports: HID++ 2.0 events (software id 0) and
/// HID++ 1.0 receiver notifications such as 0x41 device connection.
pub fn is_notification(r: &[u8]) -> bool {
    if r.len() < 4 || r[2] == 0xff || r[2] == 0x8f {
        return false;
    }
    (0x40..0x80).contains(&r[2]) && r[0] == SHORT_ID || r[3] & 0x0f == 0
}

fn spawn_reader(dev: HidDevice, tx: Sender<Vec<u8>>, notify: Option<Sender<Vec<u8>>>) {
    thread::spawn(move || {
        let mut buf = [0u8; 64];
        loop {
            match dev.read(&mut buf) {
                Ok(n) if n > 0 => {
                    let report = buf[..n].to_vec();
                    if report[0] != SHORT_ID && report[0] != LONG_ID {
                        continue;
                    }
                    if is_notification(&report) {
                        if let Some(n) = &notify {
                            let _ = n.send(report);
                        }
                        continue;
                    }
                    if tx.send(report).is_err() {
                        return;
                    }
                }
                Ok(_) => {}
                Err(_) => return,
            }
        }
    });
}
