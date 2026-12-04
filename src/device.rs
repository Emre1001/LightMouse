//! High-level G502 X PLUS operations on top of the HID++ transport.
//!
//! Every flash write follows the same pattern as OpenMouse's driver:
//! read the sector, check its CRC, change only what is modelled, write,
//! read back and compare, and restore the original bytes on any failure.

use crate::hidpp::{feature as f, Error, Result, Transport};
use crate::profile::{self, Binding, Profile, SECTOR_SIZE};
use serde::Serialize;
use std::collections::BTreeSet;
use std::sync::mpsc::Sender;

const FN_INFO: u8 = 0x00;
const FN_SET_MODE: u8 = 0x10;
const FN_GET_MODE: u8 = 0x20;
const FN_SET_CURRENT: u8 = 0x30;
const FN_GET_CURRENT: u8 = 0x40;
const FN_READ: u8 = 0x50;
const FN_ADDR_WRITE: u8 = 0x60;
const FN_WRITE: u8 = 0x70;
const FN_WRITE_END: u8 = 0x80;
/// ROM copy of the factory profile.
const ROM_FACTORY: u16 = 0x0101;

#[derive(Serialize, Clone, Debug, Default)]
pub struct Status {
    pub name: String,
    pub wired: bool,
    pub battery: Option<u8>,
    pub charging: bool,
    pub firmware: String,
    pub onboard: bool,
    pub current: u16,
    pub dpi_now: u16,
}

pub struct Mouse {
    pub t: Transport,
    profile_count: u16,
    sector_count: u16,
}

impl Mouse {
    pub fn open(sw_id: u8, notify: Option<Sender<Vec<u8>>>) -> Result<Mouse> {
        let t = Transport::open(sw_id, notify)?;
        let mut m = Mouse { t, profile_count: 5, sector_count: 16 };
        let info = m.t.call(f::ONBOARD_PROFILES, FN_INFO, &[])?;
        // [model, format, macro format, profiles, ?, buttons, sectors, size be16]
        if info[5] != 5 {
            return Err(Error::Protocol(format!("unsupported-format-{}", info[5])));
        }
        let size = u16::from_be_bytes([info[11], info[12]]) as usize;
        if size != SECTOR_SIZE {
            return Err(Error::Protocol(format!("unsupported-sector-size-{size}")));
        }
        m.profile_count = info[7] as u16;
        m.sector_count = info[10] as u16;
        Ok(m)
    }

    pub fn status(&mut self) -> Result<Status> {
        let mut s = Status { wired: self.t.wired, ..Default::default() };
        s.name = self.name().unwrap_or_else(|_| "G502 X PLUS".into());
        if let Ok(b) = self.t.call(f::UNIFIED_BATTERY, 0x10, &[]) {
            // [state of charge %, level, charging status, external power]
            if b[4] <= 100 {
                s.battery = Some(b[4]);
            }
            s.charging = matches!(b[6], 1 | 2 | 3);
        }
        if let Ok(fw) = self.t.call(f::FIRMWARE, 0x10, &[1]) {
            let prefix = String::from_utf8_lossy(&fw[5..8]).to_string();
            s.firmware = format!("{prefix} {:02x}.{:02x}.{:02x}{:02x}", fw[8], fw[9], fw[10], fw[11]);
        }
        let mode = self.t.call(f::ONBOARD_PROFILES, FN_GET_MODE, &[])?;
        s.onboard = mode[4] == 1;
        if s.onboard {
            let c = self.t.call(f::ONBOARD_PROFILES, FN_GET_CURRENT, &[])?;
            s.current = u16::from_be_bytes([c[4], c[5]]);
        }
        if let Ok(d) = self.t.call(f::ADJUSTABLE_DPI, 0x20, &[0]) {
            s.dpi_now = u16::from_be_bytes([d[5], d[6]]);
        }
        Ok(s)
    }

    fn name(&mut self) -> Result<String> {
        let len = self.t.call(f::DEVICE_NAME, 0x00, &[])?[4] as usize;
        let mut out = Vec::new();
        while out.len() < len {
            let r = self.t.call(f::DEVICE_NAME, 0x10, &[out.len() as u8])?;
            out.extend_from_slice(&r[4..20]);
        }
        out.truncate(len);
        Ok(String::from_utf8_lossy(&out).into_owned())
    }

    /// Battery only, for the tray.
    pub fn battery(&mut self) -> Result<(u8, bool)> {
        let b = self.t.call(f::UNIFIED_BATTERY, 0x10, &[])?;
        Ok((b[4].min(100), matches!(b[6], 1 | 2 | 3)))
    }

    /// Hands control back to the mouse's own memory (G HUB leaves it in host mode).
    pub fn ensure_onboard(&mut self) -> Result<()> {
        let mode = self.t.call(f::ONBOARD_PROFILES, FN_GET_MODE, &[])?;
        if mode[4] != 1 {
            self.t.call(f::ONBOARD_PROFILES, FN_SET_MODE, &[1])?;
        }
        Ok(())
    }

    pub fn current_profile(&mut self) -> Result<u16> {
        let c = self.t.call(f::ONBOARD_PROFILES, FN_GET_CURRENT, &[])?;
        Ok(u16::from_be_bytes([c[4], c[5]]))
    }

    /// Volatile switch, no flash write.
    pub fn set_current(&mut self, sector: u16) -> Result<()> {
        self.t.call(f::ONBOARD_PROFILES, FN_SET_CURRENT, &[(sector >> 8) as u8, sector as u8])?;
        Ok(())
    }

    pub fn read_sector(&mut self, sector: u16) -> Result<Vec<u8>> {
        let idx = self.t.feature(f::ONBOARD_PROFILES)?;
        let mut buf = vec![0u8; SECTOR_SIZE];
        let mut off = 0;
        while off < SECTOR_SIZE {
            let o = off.min(SECTOR_SIZE - 16);
            let r = self.t.request(idx, FN_READ, &[(sector >> 8) as u8, sector as u8, (o >> 8) as u8, o as u8])?;
            buf[o..o + 16].copy_from_slice(&r[4..20]);
            off += 16;
        }
        Ok(buf)
    }

    fn write_raw(&mut self, sector: u16, bytes: &[u8]) -> Result<()> {
        let idx = self.t.feature(f::ONBOARD_PROFILES)?;
        let n = bytes.len();
        self.t.request(idx, FN_ADDR_WRITE, &[(sector >> 8) as u8, sector as u8, 0, 0, (n >> 8) as u8, n as u8])?;
        for chunk in bytes.chunks(16) {
            let mut c = [0xffu8; 16];
            c[..chunk.len()].copy_from_slice(chunk);
            self.t.request(idx, FN_WRITE, &c)?;
        }
        self.t.request(idx, FN_WRITE_END, &[])?;
        Ok(())
    }

    /// Writes and verifies a sector; restores `backup` when anything fails.
    fn write_verified(&mut self, sector: u16, bytes: &[u8], backup: &[u8]) -> Result<()> {
        if !profile::crc_ok(bytes) {
            return Err(Error::Protocol("crc".into()));
        }
        if bytes == backup {
            return Ok(());
        }
        let result = self.write_raw(sector, bytes).and_then(|_| {
            if self.read_sector(sector)? == bytes {
                Ok(())
            } else {
                Err(Error::Protocol("verify-failed".into()))
            }
        });
        if result.is_err() && profile::crc_ok(backup) {
            let _ = self.write_raw(sector, backup);
        }
        result
    }

    pub fn directory(&mut self) -> Result<(Vec<u8>, Vec<(u16, bool)>)> {
        let d = self.read_sector(0)?;
        if !profile::crc_ok(&d) {
            return Err(Error::Protocol("directory-crc".into()));
        }
        let entries = profile::parse_directory(&d);
        Ok((d, entries))
    }

    pub fn profiles(&mut self) -> Result<Vec<Profile>> {
        let (_, entries) = self.directory()?;
        let current = self.current_profile().unwrap_or(0);
        let mut out = vec![];
        for (sector, enabled) in entries {
            let bytes = self.read_sector(sector)?;
            if !profile::crc_ok(&bytes) {
                continue;
            }
            let mut p = profile::decode(&bytes, sector, enabled, sector == current);
            for b in p.buttons.iter_mut().chain(p.gshift.iter_mut()) {
                if let Binding::Macro { sector: ms, steps } = b {
                    if let Ok(m) = self.read_sector(*ms as u16) {
                        *steps = profile::decode_macro(&m);
                    }
                }
            }
            out.push(p);
        }
        Ok(out)
    }

    /// Macro sectors referenced by any stored profile.
    fn macro_sectors_in_use(&mut self, skip_profile: u16) -> Result<BTreeSet<u8>> {
        let (_, entries) = self.directory()?;
        let mut used = BTreeSet::new();
        for (sector, _) in entries {
            if sector == skip_profile {
                continue;
            }
            let b = self.read_sector(sector)?;
            let p = profile::decode(&b, sector, true, false);
            for x in p.buttons.iter().chain(p.gshift.iter()) {
                if let Binding::Macro { sector: ms, .. } = x {
                    used.insert(*ms);
                }
            }
        }
        Ok(used)
    }

    /// Writes a whole edited profile, storing any macros it references first.
    pub fn write_profile(&mut self, mut p: Profile) -> Result<()> {
        let sector = p.sector;
        if sector == 0 || sector > self.profile_count {
            return Err(Error::Protocol("bad-sector".into()));
        }
        let base = self.read_sector(sector)?;
        if !profile::crc_ok(&base) {
            return Err(Error::Protocol("profile-crc".into()));
        }
        // Macros: each one gets its own sector after the profile sectors.
        let has_macros = p.buttons.iter().chain(p.gshift.iter()).any(|b| matches!(b, Binding::Macro { .. }));
        let mut backups: Vec<(u16, Vec<u8>)> = vec![];
        if has_macros {
            let mut used = self.macro_sectors_in_use(sector)?;
            let first_free = self.profile_count as u8 + 1;
            let last = self.sector_count as u8;
            for b in p.buttons.iter_mut().chain(p.gshift.iter_mut()) {
                let Binding::Macro { sector: ms, steps } = b else { continue };
                if steps.is_empty() {
                    *b = Binding::None;
                    continue;
                }
                let target = if *ms >= first_free && *ms < last && !used.contains(ms) {
                    *ms
                } else {
                    (first_free..last).find(|s| !used.contains(s)).ok_or(Error::Protocol("no-macro-space".into()))?
                };
                used.insert(target);
                let bytes = profile::encode_macro(steps).map_err(Error::Protocol)?;
                let old = self.read_sector(target as u16)?;
                if let Err(e) = self.write_verified(target as u16, &bytes, &old) {
                    self.restore(&backups);
                    return Err(e);
                }
                backups.push((target as u16, old));
                *ms = target;
            }
        }
        let bytes = profile::encode(&base, &p).map_err(Error::Protocol)?;
        if let Err(e) = self.write_verified(sector, &bytes, &base) {
            self.restore(&backups);
            return Err(e);
        }
        Ok(())
    }

    fn restore(&mut self, backups: &[(u16, Vec<u8>)]) {
        for (s, b) in backups {
            let _ = self.write_raw(*s, b);
        }
    }

    pub fn set_enabled(&mut self, sector: u16, enabled: bool) -> Result<()> {
        let (d, entries) = self.directory()?;
        if !enabled && entries.iter().filter(|(_, e)| *e).count() <= 1 {
            return Err(Error::Protocol("last-profile".into()));
        }
        let updated = profile::set_directory_enabled(&d, sector, enabled).ok_or(Error::Protocol("bad-sector".into()))?;
        self.write_verified(0, &updated, &d)?;
        if !enabled && self.current_profile().ok() == Some(sector) {
            if let Some((s, _)) = profile::parse_directory(&updated).into_iter().find(|(_, e)| *e) {
                let _ = self.set_current(s);
            }
        }
        Ok(())
    }

    /// Copies the factory profile from the mouse's ROM into `sector`.
    pub fn reset_profile(&mut self, sector: u16) -> Result<()> {
        if sector == 0 || sector > self.profile_count {
            return Err(Error::Protocol("bad-sector".into()));
        }
        let rom = self.read_sector(ROM_FACTORY)?;
        if !profile::crc_ok(&rom) {
            return Err(Error::Protocol("rom-crc".into()));
        }
        let base = self.read_sector(sector)?;
        self.write_verified(sector, &rom, &base)
    }

    /// Live DPI (not stored), used while dragging a slider.
    pub fn preview_dpi(&mut self, dpi: u16) -> Result<()> {
        let d = dpi.to_be_bytes();
        self.t.call(f::ADJUSTABLE_DPI, 0x30, &[0, d[0], d[1]])?;
        Ok(())
    }
}
