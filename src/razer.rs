//! Razer Viper V3 family over the Razer HID protocol.
//!
//! Report layout and command numbers follow OpenRazer (GPL-2.0-or-later,
//! `driver/razercommon.h`, `razerchromacommon.c`): one 90-byte feature report
//! per request, answered by a feature report with the same class and id.
//!
//!   0 status   1 transaction id   2-3 remaining packets   4 protocol type
//!   5 size     6 command class    7 command id            8..88 arguments
//!   88 crc (XOR of bytes 2..88)   89 reserved
//!
//! These mice have no LEDs and their button mapping is not documented, so
//! LightMouse offers DPI stages, polling rate, battery and the sleep timer.

use crate::hidpp::{Error, Result};
use hidapi::{HidApi, HidDevice};
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

pub const RAZER_VID: u16 = 0x1532;
const REPORT_LEN: usize = 90;
const TRANSACTION_ID: u8 = 0x1f;
const VARSTORE: u8 = 0x01;
const NOSTORE: u8 = 0x00;

const ST_BUSY: u8 = 0x01;
const ST_OK: u8 = 0x02;
const ST_FAILURE: u8 = 0x03;
const ST_TIMEOUT: u8 = 0x04;
const ST_NOT_SUPPORTED: u8 = 0x05;

pub const IDLE_MIN: u16 = 60;
pub const IDLE_MAX: u16 = 900;
pub const MAX_STAGES: usize = 5;

pub struct Model {
    pub pid: u16,
    pub name: &'static str,
    /// Connected through the HyperSpeed dongle.
    pub wireless: bool,
    pub dpi_max: u16,
}

pub const MODELS: &[Model] = &[
    Model { pid: 0x00b8, name: "Razer Viper V3 HyperSpeed", wireless: true, dpi_max: 26000 },
    Model { pid: 0x00c0, name: "Razer Viper V3 Pro", wireless: false, dpi_max: 35000 },
    Model { pid: 0x00c1, name: "Razer Viper V3 Pro", wireless: true, dpi_max: 35000 },
    Model { pid: 0x00de, name: "Razer Viper V3 Pro SE", wireless: false, dpi_max: 35000 },
    Model { pid: 0x00df, name: "Razer Viper V3 Pro SE", wireless: true, dpi_max: 35000 },
];

/// Classic polling-rate codes (command 0x00/0x05).
const RATES: &[(u16, u8)] = &[(1000, 0x01), (500, 0x02), (125, 0x08)];
/// HyperPolling codes (command 0x00/0x40), used by 8 kHz capable mice.
const RATES2: &[(u16, u8)] = &[(8000, 0x01), (4000, 0x02), (2000, 0x04), (1000, 0x08), (500, 0x10), (250, 0x20), (125, 0x40)];

/// XOR over bytes 2..88, as `razer_calculate_crc`.
pub fn crc(r: &[u8; REPORT_LEN]) -> u8 {
    r[2..88].iter().fold(0, |a, b| a ^ b)
}

pub fn build(class: u8, id: u8, size: u8, args: &[u8]) -> [u8; REPORT_LEN] {
    let mut r = [0u8; REPORT_LEN];
    r[1] = TRANSACTION_ID;
    r[5] = size;
    r[6] = class;
    r[7] = id;
    r[8..8 + args.len().min(80)].copy_from_slice(&args[..args.len().min(80)]);
    r[88] = crc(&r);
    r
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stages {
    pub dpi: Vec<u16>,
    /// Index into `dpi`.
    pub active: usize,
    /// Number the firmware gives the first stage (0 or 1); written back the same way.
    pub base: u8,
}

/// Parses the argument block of a get-DPI-stages reply:
/// [varstore, active stage id, count, (id, x be16, y be16, 0, 0) * count].
pub fn parse_stages(a: &[u8]) -> Stages {
    let count = (a[2] as usize).min(MAX_STAGES);
    let mut dpi = vec![];
    let mut ids = vec![];
    for i in 0..count {
        let o = 3 + i * 7;
        let x = u16::from_be_bytes([a[o + 1], a[o + 2]]);
        if x == 0 {
            break;
        }
        ids.push(a[o]);
        dpi.push(x);
    }
    let base = ids.first().copied().filter(|&b| b <= 1).unwrap_or(1);
    let active = ids.iter().position(|&id| id == a[1]).unwrap_or_else(|| (a[1].saturating_sub(base) as usize).min(dpi.len().saturating_sub(1)));
    Stages { dpi, active, base }
}

pub fn stage_args(s: &Stages) -> Vec<u8> {
    let mut a = vec![VARSTORE, s.base + s.active as u8, s.dpi.len() as u8];
    for (i, &v) in s.dpi.iter().enumerate() {
        let d = v.to_be_bytes();
        a.extend_from_slice(&[s.base + i as u8, d[0], d[1], d[0], d[1], 0, 0]);
    }
    a
}

/// Serialises requests from the window and the tray process.
struct Lock(HANDLE);

impl Lock {
    fn new() -> Lock {
        let name = crate::win::wide("Local\\LightMouse.RazerIO");
        Lock(unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) })
    }
    fn hold(&self) -> Option<Guard<'_>> {
        if self.0.is_null() {
            return None;
        }
        let r = unsafe { WaitForSingleObject(self.0, 3000) };
        (r == WAIT_OBJECT_0 || r == WAIT_ABANDONED).then_some(Guard(self))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
        }
    }
}

struct Guard<'a>(&'a Lock);

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        unsafe { ReleaseMutex(self.0 .0) };
    }
}

/// True when a supported Razer mouse is plugged in (enumeration only, no I/O).
pub fn present() -> bool {
    HidApi::new().is_ok_and(|api| api.device_list().any(|i| i.vendor_id() == RAZER_VID && MODELS.iter().any(|m| m.pid == i.product_id())))
}

pub struct Razer {
    dev: HidDevice,
    lock: Lock,
    pub model: &'static Model,
    wait: Duration,
    hyper: bool,
}

// The mutex handle is only used behind &mut self.
unsafe impl Send for Razer {}

impl Razer {
    pub fn open() -> Result<Razer> {
        let api = HidApi::new()?;
        let mut cands: Vec<(u8, std::ffi::CString, &'static Model)> = vec![];
        for info in api.device_list() {
            if info.vendor_id() != RAZER_VID {
                continue;
            }
            let Some(model) = MODELS.iter().find(|m| m.pid == info.product_id()) else { continue };
            // OpenRGB and OpenRazer talk to interface 0, the mouse collection.
            let rank = match (info.interface_number(), info.usage_page(), info.usage()) {
                (0, 0x0001, 0x0002) => 0,
                (0, _, _) => 1,
                _ => 2,
            };
            cands.push((rank, info.path().to_owned(), model));
        }
        if cands.is_empty() {
            return Err(Error::NotFound);
        }
        cands.sort_by_key(|c| c.0);
        let mut last = Error::NotFound;
        for (_, path, model) in cands {
            let Ok(dev) = api.open_path(&path) else { continue };
            let mut r = Razer {
                dev,
                lock: Lock::new(),
                model,
                // OpenRazer: 31 ms by cable, 59.9 ms through the dongle.
                wait: Duration::from_millis(if model.wireless { 60 } else { 31 }),
                hyper: false,
            };
            match r.transact(0x00, 0x81, 0x02, &[]) {
                Ok(_) => {
                    r.hyper = r.transact(0x00, 0xc0, 0x01, &[]).is_ok_and(|a| RATES2.iter().any(|x| x.1 == a[1]));
                    return Ok(r);
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// Sends one command and returns the 80 argument bytes of the reply.
    fn transact(&mut self, class: u8, id: u8, size: u8, args: &[u8]) -> Result<Vec<u8>> {
        let req = build(class, id, size, args);
        let _guard = self.lock.hold();
        let mut out = [0u8; REPORT_LEN + 1];
        out[1..].copy_from_slice(&req);
        let mut attempt = 0;
        loop {
            attempt += 1;
            self.dev.send_feature_report(&out).map_err(|e| Error::Hid(e.to_string()))?;
            thread::sleep(self.wait);
            let deadline = Instant::now() + Duration::from_millis(800);
            let status = loop {
                let mut buf = [0u8; REPORT_LEN + 1];
                let n = self.dev.get_feature_report(&mut buf).map_err(|e| Error::Hid(e.to_string()))?;
                // Some stacks return the report without the leading report id.
                let r: &[u8] = if n == REPORT_LEN { &buf[..REPORT_LEN] } else { &buf[1..] };
                let status = r[0];
                if status == ST_OK && r[6] == class && r[7] == id {
                    return Ok(r[8..88].to_vec());
                }
                if status != ST_BUSY && status != 0 && r[6] == class && r[7] == id {
                    break status;
                }
                if Instant::now() >= deadline {
                    break ST_TIMEOUT;
                }
                thread::sleep(Duration::from_millis(15));
            };
            match status {
                ST_NOT_SUPPORTED => return Err(Error::Device(ST_NOT_SUPPORTED)),
                ST_FAILURE if attempt >= 3 => return Err(Error::Device(ST_FAILURE)),
                // Asleep or out of range: the dongle answers with a timeout.
                ST_TIMEOUT if attempt >= 3 => return Err(Error::Timeout),
                _ if attempt >= 3 => return Err(Error::Device(status)),
                _ => thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    pub fn firmware(&mut self) -> Result<String> {
        let a = self.transact(0x00, 0x81, 0x02, &[])?;
        Ok(format!("v{}.{}", a[0], a[1]))
    }

    /// (percent, charging)
    pub fn battery(&mut self) -> Result<(u8, bool)> {
        let a = self.transact(0x07, 0x80, 0x02, &[])?;
        let level = ((a[1] as u32 * 100 + 127) / 255) as u8;
        let charging = self.transact(0x07, 0x84, 0x02, &[]).map(|c| c[1] == 1).unwrap_or(false);
        Ok((level, charging))
    }

    pub fn rates(&self) -> Vec<u16> {
        let mut r: Vec<u16> = if self.hyper { RATES2.iter().map(|x| x.0).collect() } else { RATES.iter().map(|x| x.0).collect() };
        r.sort_unstable();
        r
    }

    pub fn rate(&mut self) -> Result<u16> {
        if self.hyper {
            let a = self.transact(0x00, 0xc0, 0x01, &[])?;
            return Ok(RATES2.iter().find(|x| x.1 == a[1]).map(|x| x.0).unwrap_or(1000));
        }
        let a = self.transact(0x00, 0x85, 0x01, &[])?;
        Ok(RATES.iter().find(|x| x.1 == a[0]).map(|x| x.0).unwrap_or(1000))
    }

    pub fn set_rate(&mut self, hz: u16) -> Result<()> {
        if self.hyper {
            let code = RATES2.iter().find(|x| x.0 == hz).ok_or(Error::Protocol("report rate".into()))?.1;
            // Synapse sends HyperPolling requests twice, with 0x00 and 0x01 (OpenRazer).
            self.transact(0x00, 0x40, 0x02, &[0x00, code])?;
            let _ = self.transact(0x00, 0x40, 0x02, &[0x01, code]);
            return Ok(());
        }
        let code = RATES.iter().find(|x| x.0 == hz).ok_or(Error::Protocol("report rate".into()))?.1;
        self.transact(0x00, 0x05, 0x01, &[code])?;
        Ok(())
    }

    pub fn stages(&mut self) -> Result<Stages> {
        let a = self.transact(0x04, 0x86, 0x26, &[VARSTORE])?;
        let s = parse_stages(&a);
        if s.dpi.is_empty() {
            return Err(Error::Protocol("dpi-stages".into()));
        }
        Ok(s)
    }

    pub fn set_stages(&mut self, s: &Stages) -> Result<()> {
        if s.dpi.is_empty() || s.dpi.len() > MAX_STAGES || s.active >= s.dpi.len() {
            return Err(Error::Protocol("dpi stages".into()));
        }
        if let Some(v) = s.dpi.iter().find(|&&v| !(100..=self.model.dpi_max).contains(&v)) {
            return Err(Error::Protocol(format!("dpi {v}")));
        }
        self.transact(0x04, 0x06, 0x26, &stage_args(s))?;
        // Apply the active stage right away; the stage table alone does not move the sensor.
        let d = s.dpi[s.active].to_be_bytes();
        let _ = self.transact(0x04, 0x05, 0x07, &[VARSTORE, d[0], d[1], d[0], d[1], 0, 0]);
        Ok(())
    }

    /// Live DPI, not stored.
    pub fn preview_dpi(&mut self, dpi: u16) -> Result<()> {
        let d = dpi.clamp(100, self.model.dpi_max).to_be_bytes();
        self.transact(0x04, 0x05, 0x07, &[NOSTORE, d[0], d[1], d[0], d[1], 0, 0])?;
        Ok(())
    }

    pub fn dpi_now(&mut self) -> Result<u16> {
        let a = self.transact(0x04, 0x85, 0x07, &[NOSTORE])?;
        Ok(u16::from_be_bytes([a[1], a[2]]))
    }

    /// Seconds without use before the mouse sleeps.
    pub fn idle(&mut self) -> Result<u16> {
        let a = self.transact(0x07, 0x83, 0x02, &[])?;
        Ok(u16::from_be_bytes([a[0], a[1]]))
    }

    pub fn set_idle(&mut self, s: u16) -> Result<()> {
        let s = s.clamp(IDLE_MIN, IDLE_MAX).to_be_bytes();
        self.transact(0x07, 0x03, 0x02, &[s[0], s[1]])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_and_crc() {
        let r = build(0x04, 0x86, 0x26, &[VARSTORE]);
        assert_eq!(&r[..9], &[0x00, 0x1f, 0, 0, 0, 0x26, 0x04, 0x86, 0x01]);
        assert_eq!(r[88], 0x26 ^ 0x04 ^ 0x86 ^ 0x01);
        assert_eq!(r[89], 0);
    }

    #[test]
    fn stages_roundtrip() {
        // OpenRazer's documented reply: varstore, active 2, 4 stages, 1-based ids.
        let mut a = vec![0x01, 0x02, 0x04];
        for (i, v) in [800u16, 1600, 3200, 6400].iter().enumerate() {
            let d = v.to_be_bytes();
            a.extend_from_slice(&[i as u8 + 1, d[0], d[1], d[0], d[1], 0, 0]);
        }
        a.resize(80, 0);
        let s = parse_stages(&a);
        assert_eq!(s, Stages { dpi: vec![800, 1600, 3200, 6400], active: 1, base: 1 });
        assert_eq!(stage_args(&s)[..], a[..3 + 4 * 7]);
    }
}
