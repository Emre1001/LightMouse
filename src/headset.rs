//! Battery of 2.4 GHz headsets on the Megawin dongle 0E6A:0110 (Attack Shark L90;
//! the same dongle ships with the AULA G7, ABKO MR600 and others).
//!
//! No vendor documentation exists. Found on a real L90 by reading only: a
//! GET_REPORT for input report 0xBC on the consumer-control collection returns
//! an 8-byte state block at offset 16 of the 32-byte report:
//!
//!   16 01   ?                      20-21 battery voltage, mV, little endian
//!   17 55   battery percent (85)   22 01 ?
//!   18 01   ?                      23 06 ?
//!   19 03   link: 03 connected, 0f headset off (or charging, when it cannot connect)
//!
//! The dongle keeps the last percent and voltage while the headset is off, so
//! the level is only reported as current while the link byte says connected.
//! Nothing is ever written to the headset.

use std::ffi::CStr;
use windows_sys::Win32::Devices::HumanInterfaceDevice::HidD_GetInputReport;
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};

const DONGLES: &[(u16, u16)] = &[(0x0e6a, 0x0110)];
const REPORT_ID: u8 = 0xbc;
const REPORT_LEN: usize = 32;
const LINK_CONNECTED: u8 = 0x03;

#[derive(serde::Serialize, Clone, Debug, PartialEq, Default)]
pub struct Headset {
    pub name: String,
    /// The headset is on and linked to the dongle.
    pub connected: bool,
    /// Last known level; current only while `connected`.
    pub battery: Option<u8>,
    pub millivolts: Option<u16>,
}

/// Parses a 0xBC input report as described above.
pub fn parse(r: &[u8]) -> Option<(bool, Option<u8>, Option<u16>)> {
    if r.len() < 24 {
        return None;
    }
    let b = &r[16..24];
    if b.iter().all(|&x| x == 0) {
        return None;
    }
    let connected = b[3] == LINK_CONNECTED;
    let battery = (1..=100).contains(&b[1]).then_some(b[1]);
    let mv = u16::from_le_bytes([b[4], b[5]]);
    let millivolts = (2800..=4500).contains(&mv).then_some(mv);
    Some((connected, battery, millivolts))
}

fn display_name(product: Option<&str>) -> String {
    match product.map(str::trim) {
        Some("L90") | None | Some("") => "Attack Shark L90".into(),
        Some(p) => p.to_string(),
    }
}

/// Reads the first supported headset dongle. None when no dongle is plugged in.
pub fn read() -> Option<Headset> {
    let api = hidapi::HidApi::new().ok()?;
    let info = api.device_list().find(|i| {
        DONGLES.contains(&(i.vendor_id(), i.product_id())) && i.usage_page() == 0x000c && i.usage() == 0x0001
    })?;
    let name = display_name(info.product_string());
    let mut h = Headset { name, ..Default::default() };
    if let Some((connected, battery, mv)) = get_report(info.path()) {
        h.connected = connected;
        h.battery = battery;
        h.millivolts = mv;
    }
    Some(h)
}

fn get_report(path: &CStr) -> Option<(bool, Option<u8>, Option<u16>)> {
    let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain(Some(0)).collect();
    unsafe {
        let open = |access: u32| -> HANDLE {
            CreateFileW(wide.as_ptr(), access, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut())
        };
        let mut h = open(GENERIC_READ | GENERIC_WRITE);
        if h == INVALID_HANDLE_VALUE {
            h = open(0);
        }
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut buf = [0u8; REPORT_LEN];
        buf[0] = REPORT_ID;
        let ok = HidD_GetInputReport(h, buf.as_mut_ptr() as *mut _, REPORT_LEN as u32);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        parse(&buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(state: [u8; 8]) -> [u8; 32] {
        let mut r = [0u8; 32];
        r[16..24].copy_from_slice(&state);
        r
    }

    #[test]
    fn l90_connected_and_off() {
        // Captured from a real Attack Shark L90.
        assert_eq!(parse(&report([0x01, 0x55, 0x01, 0x03, 0xd4, 0x0e, 0x01, 0x06])), Some((true, Some(85), Some(3796))));
        assert_eq!(parse(&report([0x01, 0x55, 0x01, 0x0f, 0xd4, 0x0e, 0x01, 0x06])), Some((false, Some(85), Some(3796))));
        assert_eq!(parse(&[0u8; 32]), None);
        assert_eq!(display_name(Some("L90")), "Attack Shark L90");
        assert_eq!(display_name(Some("AULA-G7")), "AULA-G7");
    }
}
