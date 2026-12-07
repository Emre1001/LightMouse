//! High-level mouse operations. `Mouse` is the Logitech G502 X PLUS on top of
//! HID++; `Device` hides whether a Logitech or a Razer mouse is connected.
//!
//! Every flash write follows the same pattern as OpenMouse's driver:
//! read the sector, check its CRC, change only what is modelled, write,
//! read back and compare, and restore the original bytes on any failure.

use crate::hidpp::{feature as f, Error, Result, Transport};
use crate::profile::{self, Binding, Lighting, Profile, SECTOR_SIZE};
use crate::razer::{self, Razer, Stages};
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

/// What the connected mouse can do; the window hides everything else.
#[derive(Serialize, Clone, Debug)]
pub struct Caps {
    pub vendor: &'static str,
    /// Five onboard profiles, enable/disable, reset, per-program switching.
    pub profiles: bool,
    pub buttons: bool,
    pub lighting: bool,
    pub dpi_min: u16,
    pub dpi_max: u16,
    pub dpi_step: u16,
    pub stages: u8,
    pub rates: Vec<u16>,
    /// Range of `Profile::sleep_s` in seconds.
    pub sleep_min: u16,
    pub sleep_max: u16,
}

impl Default for Caps {
    fn default() -> Self {
        Caps {
            vendor: "logitech",
            profiles: true,
            buttons: true,
            lighting: true,
            dpi_min: profile::DPI_MIN,
            dpi_max: profile::DPI_MAX,
            dpi_step: profile::DPI_STEP,
            stages: 5,
            rates: profile::RATES.to_vec(),
            sleep_min: profile::POWERSAVE_MIN,
            sleep_max: profile::POWERSAVE_MAX,
        }
    }
}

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
    pub caps: Caps,
}

/// Raw directory sector plus its (sector, enabled) entries.
pub type Directory = (Vec<u8>, Vec<(u16, bool)>);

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
            s.charging = matches!(b[6], 1..=3);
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

    /// Raw directory sector and its (sector, enabled) entries.
    pub fn directory(&mut self) -> Result<Directory> {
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

    /// Live report rate through 0x8060, if the mouse accepts it in onboard mode.
    pub fn apply_rate(&mut self, hz: u16) -> Result<()> {
        if self.t.feature(f::REPORT_RATE)? == 0 || hz == 0 {
            return Ok(());
        }
        let interval = (1000 / hz.clamp(125, 1000)) as u8;
        self.t.call(f::REPORT_RATE, 0x20, &[interval])?;
        Ok(())
    }

    /// Live DPI (not stored): applies a stored value right away.
    pub fn preview_dpi(&mut self, dpi: u16) -> Result<()> {
        let d = dpi.to_be_bytes();
        self.t.call(f::ADJUSTABLE_DPI, 0x30, &[0, d[0], d[1]])?;
        Ok(())
    }
}

// ---------------------------------------------------------------- any mouse

pub enum Device {
    Logi(Mouse),
    Razer(Razer),
}

impl Device {
    /// Opens a supported Logitech mouse, otherwise a Razer Viper V3. A Razer that is
    /// plugged in is tried first: probing a Logitech receiver that only serves a
    /// keyboard can take seconds, finding no Razer takes none.
    pub fn open(sw_id: u8, notify: Option<Sender<Vec<u8>>>) -> Result<Device> {
        if razer::present() {
            if let Ok(r) = Razer::open() {
                return Ok(Device::Razer(r));
            }
        }
        let logi = match Mouse::open(sw_id, notify) {
            Ok(m) => return Ok(Device::Logi(m)),
            Err(e) => e,
        };
        match Razer::open() {
            Ok(r) => Ok(Device::Razer(r)),
            // Report the Logitech reason (e.g. unsupported format) when there is no Razer.
            Err(Error::NotFound) => Err(logi),
            Err(e) if matches!(logi, Error::NotFound) => Err(e),
            Err(_) => Err(logi),
        }
    }

    pub fn logi(&mut self) -> Option<&mut Mouse> {
        match self {
            Device::Logi(m) => Some(m),
            Device::Razer(_) => None,
        }
    }

    pub fn status(&mut self) -> Result<Status> {
        match self {
            Device::Logi(m) => m.status(),
            Device::Razer(r) => {
                let mut s = Status {
                    name: r.model.name.into(),
                    wired: !r.model.wireless,
                    onboard: true,
                    current: 1,
                    caps: Caps {
                        vendor: "razer",
                        profiles: false,
                        buttons: false,
                        lighting: false,
                        dpi_min: 100,
                        dpi_max: r.model.dpi_max,
                        dpi_step: 50,
                        stages: razer::MAX_STAGES as u8,
                        rates: r.rates(),
                        sleep_min: razer::IDLE_MIN,
                        sleep_max: razer::IDLE_MAX,
                    },
                    ..Default::default()
                };
                // The firmware answers even when the mouse itself is out of range.
                s.firmware = r.firmware()?;
                match r.battery() {
                    Ok((b, c)) => {
                        s.battery = Some(b);
                        s.charging = c;
                    }
                    Err(Error::Timeout) => return Err(Error::Timeout),
                    Err(_) => {}
                }
                s.dpi_now = r.dpi_now().unwrap_or(0);
                Ok(s)
            }
        }
    }

    pub fn ensure_onboard(&mut self) -> Result<()> {
        match self {
            Device::Logi(m) => m.ensure_onboard(),
            Device::Razer(_) => Ok(()),
        }
    }

    pub fn set_current(&mut self, sector: u16) -> Result<()> {
        match self {
            Device::Logi(m) => m.set_current(sector),
            Device::Razer(_) => Ok(()),
        }
    }

    pub fn profiles(&mut self) -> Result<Vec<Profile>> {
        match self {
            Device::Logi(m) => m.profiles(),
            Device::Razer(r) => {
                let st = r.stages()?;
                let rate = r.rate().unwrap_or(1000);
                let sleep = r.idle().unwrap_or(300);
                Ok(vec![Profile {
                    sector: 1,
                    enabled: true,
                    active: true,
                    name: String::new(),
                    rate,
                    dpi_default: st.active as u8,
                    dpi_shift: 0,
                    dpi: st.dpi,
                    buttons: vec![],
                    gshift: vec![],
                    lighting: Lighting { effect: "off".into(), color: "#38cdd8".into(), speed: 4000, brightness: 100 },
                    idle_light: "off".into(),
                    sleep_s: sleep,
                }])
            }
        }
    }

    /// (sector, name) of every enabled profile, for the tray menu.
    pub fn profile_names(&mut self) -> Result<Vec<(u16, String)>> {
        let Device::Logi(m) = self else { return Ok(vec![]) };
        let (_, dir) = m.directory()?;
        let mut out = vec![];
        for (sector, enabled) in dir {
            if enabled {
                let bytes = m.read_sector(sector)?;
                out.push((sector, profile::decode(&bytes, sector, true, false).name));
            }
        }
        Ok(out)
    }

    /// Stores `p` and returns the stored state.
    pub fn save_profile(&mut self, p: Profile) -> Result<Option<Profile>> {
        let s = p.sector;
        match self {
            Device::Logi(m) => {
                let dpi = p.dpi.get(p.dpi_default as usize).copied();
                let rate = p.rate;
                m.write_profile(p)?;
                if m.current_profile().ok() == Some(s) {
                    // Selecting the profile that is already active is ignored by some
                    // firmware, so the new values would only apply after a profile
                    // switch. Push DPI and report rate to the sensor directly as well.
                    let _ = m.set_current(s);
                    if let Some(d) = dpi {
                        let _ = m.preview_dpi(d);
                    }
                    let _ = m.apply_rate(rate);
                }
            }
            Device::Razer(r) => {
                let old = r.stages()?;
                let next = Stages { dpi: p.dpi.clone(), active: (p.dpi_default as usize).min(p.dpi.len().saturating_sub(1)), base: old.base };
                if next != old {
                    r.set_stages(&next)?;
                }
                match r.rate() {
                    Ok(v) if v == p.rate => {}
                    Ok(_) => r.set_rate(p.rate)?,
                    // Unreadable rate: still try, but a model without it must not fail the save.
                    Err(_) => {
                        let _ = r.set_rate(p.rate);
                    }
                }
                // Only models that report a sleep timer get one written.
                if let Ok(v) = r.idle() {
                    if v != p.sleep_s {
                        r.set_idle(p.sleep_s)?;
                    }
                }
            }
        }
        Ok(self.profiles()?.into_iter().find(|x| x.sector == s))
    }

    pub fn set_enabled(&mut self, sector: u16, enabled: bool) -> Result<()> {
        match self {
            Device::Logi(m) => m.set_enabled(sector, enabled),
            Device::Razer(_) => Err(Error::Protocol("unsupported".into())),
        }
    }

    pub fn reset_profile(&mut self, sector: u16) -> Result<()> {
        match self {
            Device::Logi(m) => {
                m.reset_profile(sector)?;
                if m.current_profile().ok() == Some(sector) {
                    let _ = m.set_current(sector);
                }
                Ok(())
            }
            Device::Razer(_) => Err(Error::Protocol("unsupported".into())),
        }
    }

    pub fn preview_dpi(&mut self, dpi: u16) -> Result<()> {
        match self {
            Device::Logi(m) => m.preview_dpi(dpi),
            Device::Razer(r) => r.preview_dpi(dpi),
        }
    }
}
