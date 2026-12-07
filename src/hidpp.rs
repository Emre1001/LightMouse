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

/// Feature ids; some are only used by the probe example.
#[allow(dead_code)]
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
    #[allow(dead_code)]
    pub product_id: u16,
    pub wired: bool,
    sw_id: u8,
    features: std::collections::HashMap<u16, u8>,
}

impl Transport {
    /// Opens the first G502 X receiver or cable that answers and finds the mouse's
    /// device index. Every receiver is tried in turn, so a second LIGHTSPEED
    /// receiver (for example a keyboard's) no longer hides the mouse.
    /// `sw_id` (1..15) tags our requests so two processes can share the device.
    pub fn open(sw_id: u8, notify: Option<Sender<Vec<u8>>>) -> Result<Self> {
        let api = HidApi::new()?;
        // (group, pid, short path, long path); the cable comes first.
        let mut groups: Vec<(String, u16, Option<std::ffi::CString>, Option<std::ffi::CString>)> = vec![];
        for info in api.device_list() {
            if info.vendor_id() != LOGITECH_VID || info.usage_page() != VENDOR_PAGE {
                continue;
            }
            let p = info.product_id();
            if !RECEIVERS.contains(&p) && !WIRED.contains(&p) {
                continue;
            }
            let key = collection_group(&info.path().to_string_lossy());
            let i = match groups.iter().position(|g| g.0 == key) {
                Some(i) => i,
                None => {
                    groups.push((key, p, None, None));
                    groups.len() - 1
                }
            };
            match info.usage() {
                0x0001 => groups[i].2 = Some(info.path().to_owned()),
                0x0002 => groups[i].3 = Some(info.path().to_owned()),
                _ => {}
            }
        }
        groups.sort_by_key(|g| !WIRED.contains(&g.1));
        let mut last = Error::NotFound;
        for (_, pid, short_path, long_path) in groups {
            let Some(long_path) = long_path else { continue };
            match Self::open_group(&api, pid, short_path, long_path, sw_id, notify.clone()) {
                Ok(t) => return Ok(t),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn open_group(
        api: &HidApi,
        pid: u16,
        short_path: Option<std::ffi::CString>,
        long_path: std::ffi::CString,
        sw_id: u8,
        notify: Option<Sender<Vec<u8>>>,
    ) -> Result<Self> {
        let long = api.open_path(&long_path)?;
        let (tx, rx) = mpsc::channel();
        // Reader threads own their own handles; Windows HID allows shared opens.
        // They end once this transport (and with it the receiving end) is dropped.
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

/// Windows lists each HID collection of one interface as its own path
/// (`...&mi_02&col01#8&1e3a&0&0000#{guid}`). This strips the collection parts,
/// so the short and long collection of the same receiver share one key.
fn collection_group(path: &str) -> String {
    let p = path.to_ascii_lowercase();
    let parts: Vec<&str> = p.split('#').collect();
    if parts.len() < 3 {
        return p;
    }
    let id = match parts[1].find("&col") {
        Some(i) => format!("{}{}", &parts[1][..i], parts[1].get(i + 6..).unwrap_or("")),
        None => parts[1].to_string(),
    };
    let inst = parts[2].rsplit_once('&').map(|(a, _)| a).unwrap_or(parts[2]);
    format!("{id}#{inst}")
}

/// HID++ 2.0 event number of a notification (high nibble of byte 3).
pub fn event_number(r: &[u8]) -> u8 {
    r.get(3).map(|b| b >> 4).unwrap_or(0xff)
}

/// True for unsolicited reports: HID++ 2.0 events (software id 0) and
/// HID++ 1.0 receiver notifications such as 0x41 device connection.
pub fn is_notification(r: &[u8]) -> bool {
    if r.len() < 4 || r[2] == 0xff || r[2] == 0x8f {
        return false;
    }
    (r[0] == SHORT_ID && (0x40..0x80).contains(&r[2])) || r[3] & 0x0f == 0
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collections_of_one_receiver_share_a_group() {
        let a = r"\\?\hid#vid_046d&pid_c539&mi_02&col01#8&1e3a2b4c&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let b = r"\\?\HID#VID_046D&PID_C539&MI_02&Col02#8&1e3a2b4c&0&0001#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        let other = r"\\?\hid#vid_046d&pid_c539&mi_02&col02#8&99999999&0&0001#{4d1e55b2-f16f-11cf-88cb-001111000030}";
        assert_eq!(collection_group(a), collection_group(b));
        assert_ne!(collection_group(a), collection_group(other));
    }

    #[test]
    fn notifications() {
        // Unified battery event from the device (software id 0).
        assert!(is_notification(&[0x11, 0x01, 0x06, 0x00, 80, 0, 0]));
        // Our own reply (software id 0x0b).
        assert!(!is_notification(&[0x11, 0x01, 0x06, 0x1b, 80, 0, 0]));
        // Receiver: device connection.
        assert!(is_notification(&[0x10, 0x01, 0x41, 0x0c, 0x40, 0, 0]));
        assert_eq!(event_number(&[0x11, 0x01, 0x0e, 0x10, 0, 0, 0]), 1);
    }
}
