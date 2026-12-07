//! HID++ 0x8100 onboard profile codec for the G502 X PLUS (profile format 5).
//!
//! Byte layout ported from OpenMouse `onboard-profiles.ts` (AGPL-3.0) and
//! libratbag, confirmed against the memory of a real G502 X PLUS:
//!
//! 0x00 report interval (ms)   0x01 default DPI slot   0x02 DPI-shift slot
//! 0x03 5 x u16le DPI          0x1c power-save s       0x1e power-off s
//! 0x20 16 x 4 button records  0x60 16 x 4 G-Shift records
//! 0xa0 name (UTF-16LE, 0x30)  0xd0 2 x 11 lighting (active)
//! 0xe6 2 x 11 lighting (power save, after 0x1c seconds without use)
//! 0xfd CRC-16/CCITT-FALSE, big-endian

use serde::{Deserialize, Serialize};

pub const SECTOR_SIZE: usize = 255;
pub const BUTTONS: usize = 13;
const OFF_RATE: usize = 0x00;
const OFF_DPI_DEFAULT: usize = 0x01;
const OFF_DPI_SHIFT: usize = 0x02;
const OFF_DPI: usize = 0x03;
const OFF_BUTTONS: usize = 0x20;
const OFF_GSHIFT: usize = 0x60;
const OFF_NAME: usize = 0xa0;
const NAME_BYTES: usize = 0x30;
pub const NAME_MAX: usize = NAME_BYTES / 2 - 1;
const OFF_LIGHT: [usize; 2] = [0xd0, 0xdb];
const OFF_IDLE_LIGHT: [usize; 2] = [0xe6, 0xf1];
const OFF_POWERSAVE: usize = 0x1c;
const OFF_POWEROFF: usize = 0x1e;
pub const POWERSAVE_MIN: u16 = 10;
/// The factory power-off time is 300 s; power save has to start before that.
pub const POWERSAVE_MAX: u16 = 300;
pub const DPI_MIN: u16 = 100;
pub const DPI_MAX: u16 = 25600;
pub const DPI_STEP: u16 = 50;
pub const RATES: [u16; 4] = [125, 250, 500, 1000];

/// CRC-16/CCITT-FALSE over everything but the trailing two bytes.
pub fn crc(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xffff;
    for &b in &bytes[..bytes.len() - 2] {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

pub fn crc_ok(bytes: &[u8]) -> bool {
    bytes.len() > 2 && crc(bytes) == u16::from_be_bytes([bytes[bytes.len() - 2], bytes[bytes.len() - 1]])
}

pub fn apply_crc(bytes: &mut [u8]) {
    let c = crc(bytes).to_be_bytes();
    let n = bytes.len();
    bytes[n - 2] = c[0];
    bytes[n - 1] = c[1];
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Binding {
    None,
    /// Mouse button bit mask: 1 left, 2 right, 4 middle, 8 back, 16 forward.
    Mouse { mask: u16 },
    /// HID keyboard usage plus modifier bits (1 Ctrl, 2 Shift, 4 Alt, 8 Win; +16 for right side).
    Key { mods: u8, key: u8 },
    /// HID consumer-page usage (media keys).
    Consumer { usage: u16 },
    /// Built-in mouse function (DPI, profile, G-Shift, tilt ...).
    Special { code: u8 },
    /// Onboard macro. `sector` is 0 for a new macro that still needs storage.
    Macro { sector: u8, steps: Vec<MacroStep> },
    /// Anything we do not decode, kept verbatim.
    Raw { bytes: [u8; 4] },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum MacroStep {
    Down { key: u8, mods: u8 },
    Up { key: u8, mods: u8 },
    Delay { ms: u16 },
}

impl Binding {
    pub fn decode(r: &[u8]) -> Binding {
        match (r[0], r[1]) {
            (0xff, _) => Binding::None,
            (0x80, 0x01) => Binding::Mouse { mask: u16::from_be_bytes([r[2], r[3]]) },
            (0x80, 0x02) => Binding::Key { mods: r[2], key: r[3] },
            (0x80, 0x03) => Binding::Consumer { usage: u16::from_be_bytes([r[2], r[3]]) },
            (0x90, code) => Binding::Special { code },
            // libratbag: {type 0, page (sector), 0, offset}
            (0x00, sector) if sector > 0 && r[3] == 0 => Binding::Macro { sector, steps: vec![] },
            _ => Binding::Raw { bytes: [r[0], r[1], r[2], r[3]] },
        }
    }

    pub fn encode(&self) -> [u8; 4] {
        match self {
            Binding::None => [0xff; 4],
            Binding::Mouse { mask } => {
                let m = mask.to_be_bytes();
                [0x80, 0x01, m[0], m[1]]
            }
            Binding::Key { mods, key } => [0x80, 0x02, *mods, *key],
            Binding::Consumer { usage } => {
                let u = usage.to_be_bytes();
                [0x80, 0x03, u[0], u[1]]
            }
            Binding::Special { code } => [0x90, *code, 0x00, 0x00],
            Binding::Macro { sector, .. } => [0x00, *sector, 0x00, 0x00],
            Binding::Raw { bytes } => *bytes,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Lighting {
    /// off | static | breathe | cycle | factory | custom
    pub effect: String,
    pub color: String,
    pub speed: u16,
    pub brightness: u8,
}

const FACTORY_LIGHT: [u8; 11] = [0x0f, 0, 0, 0, 0, 0, 0, 0, 0x64, 0, 0];
/// Factory power-save record of the G502 X PLUS (its own dimmed idle animation).
const FACTORY_IDLE_LIGHT: [u8; 11] = [0x10, 0, 0, 0, 0, 0, 0, 0, 0x64, 0, 0];

impl Lighting {
    fn decode(r: &[u8]) -> Lighting {
        let color = |o: usize| format!("#{:02x}{:02x}{:02x}", r[o], r[o + 1], r[o + 2]);
        let pct = |v: u8| if v == 0 || v > 100 { 100 } else { v };
        match r[0] {
            0x00 => Lighting { effect: "off".into(), color: "#00d1e0".into(), speed: 4000, brightness: 100 },
            0x01 => {
                // Brightness is baked into the stored colour; split it out again so the
                // slider shows what was set instead of jumping back to 100 %.
                let max = r[1].max(r[2]).max(r[3]);
                if max == 0 {
                    return Lighting { effect: "static".into(), color: "#000000".into(), speed: 4000, brightness: 100 };
                }
                let up = |v: u8| ((v as u32 * 255 + max as u32 / 2) / max as u32).min(255) as u8;
                Lighting {
                    effect: "static".into(),
                    color: format!("#{:02x}{:02x}{:02x}", up(r[1]), up(r[2]), up(r[3])),
                    speed: 4000,
                    brightness: ((max as u32 * 100 + 127) / 255).max(1) as u8,
                }
            }
            0x0a => Lighting {
                effect: "breathe".into(),
                color: color(1),
                speed: u16::from_be_bytes([r[4], r[5]]).clamp(1000, 20000),
                brightness: pct(r[7]),
            },
            0x03 => Lighting {
                effect: "cycle".into(),
                color: "#00d1e0".into(),
                speed: u16::from_be_bytes([r[6], r[7]]).clamp(1000, 20000),
                brightness: pct(r[8]),
            },
            0x0f => Lighting { effect: "factory".into(), color: "#00d1e0".into(), speed: 4000, brightness: 100 },
            _ => Lighting { effect: "custom".into(), color: "#00d1e0".into(), speed: 4000, brightness: 100 },
        }
    }

    fn encode(&self) -> Option<[u8; 11]> {
        let rgb = parse_color(&self.color);
        let speed = self.speed.clamp(1000, 20000).to_be_bytes();
        let pct = self.brightness.clamp(1, 100);
        let mut r = [0u8; 11];
        match self.effect.as_str() {
            "off" => {}
            "static" => {
                // Brightness scales the colour itself; the record has no level byte.
                r[0] = 0x01;
                for i in 0..3 {
                    r[1 + i] = ((rgb[i] as u32 * pct as u32 + 50) / 100) as u8;
                }
            }
            "breathe" => {
                r[0] = 0x0a;
                r[1..4].copy_from_slice(&rgb);
                r[4] = speed[0];
                r[5] = speed[1];
                r[7] = pct;
            }
            "cycle" => {
                r[0] = 0x03;
                r[6] = speed[0];
                r[7] = speed[1];
                r[8] = pct;
            }
            "factory" => r = FACTORY_LIGHT,
            _ => return None,
        }
        Some(r)
    }
}

fn parse_color(s: &str) -> [u8; 3] {
    let v = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0x00d1e0);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Profile {
    pub sector: u16,
    pub enabled: bool,
    pub active: bool,
    pub name: String,
    pub rate: u16,
    pub dpi: Vec<u16>,
    pub dpi_default: u8,
    pub dpi_shift: u8,
    pub buttons: Vec<Binding>,
    pub gshift: Vec<Binding>,
    pub lighting: Lighting,
    /// Lighting while the mouse rests: off | factory | same | custom.
    #[serde(default = "default_idle")]
    pub idle_light: String,
    /// Seconds without use before the power-save lighting starts.
    pub sleep_s: u16,
}

fn default_idle() -> String {
    "same".into()
}

fn decode_idle(bytes: &[u8]) -> String {
    let rec = &bytes[OFF_IDLE_LIGHT[0]..OFF_IDLE_LIGHT[0] + 11];
    let active = &bytes[OFF_LIGHT[0]..OFF_LIGHT[0] + 11];
    if rec[0] == 0x00 || rec[0] == 0xff {
        "off".into()
    } else if rec == FACTORY_IDLE_LIGHT {
        "factory".into()
    } else if rec == active {
        "same".into()
    } else {
        "custom".into()
    }
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

pub fn decode(bytes: &[u8], sector: u16, enabled: bool, active: bool) -> Profile {
    let interval = bytes[OFF_RATE];
    let rate = if interval == 0 || interval == 0xff { 1000 } else { 1000 / interval as u16 };
    let dpi: Vec<u16> = (0..5)
        .map(|i| u16le(bytes, OFF_DPI + i * 2))
        .take_while(|&v| v != 0 && v != 0xffff)
        .collect();
    let clamp_idx = |v: u8| if (v as usize) < dpi.len() { v } else { 0 };
    let name = decode_name(&bytes[OFF_NAME..OFF_NAME + NAME_BYTES]);
    let table = |off: usize| (0..BUTTONS).map(|i| Binding::decode(&bytes[off + i * 4..off + i * 4 + 4])).collect();
    let sleep = u16le(bytes, OFF_POWERSAVE);
    Profile {
        sector,
        enabled,
        active,
        name,
        rate,
        dpi_default: clamp_idx(bytes[OFF_DPI_DEFAULT]),
        dpi_shift: clamp_idx(bytes[OFF_DPI_SHIFT]),
        dpi,
        buttons: table(OFF_BUTTONS),
        gshift: table(OFF_GSHIFT),
        lighting: Lighting::decode(&bytes[OFF_LIGHT[0]..OFF_LIGHT[0] + 11]),
        idle_light: decode_idle(bytes),
        sleep_s: if sleep == 0xffff || sleep == 0 { 60 } else { sleep },
    }
}

fn decode_name(b: &[u8]) -> String {
    if b.iter().all(|&x| x == 0xff) {
        return String::new();
    }
    let units: Vec<u16> = b.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0 && u != 0xffff).collect();
    let s = String::from_utf16_lossy(&units);
    // G HUB writes this placeholder when the user never named the profile.
    if s == "PROFILE_NAME_DEFAULT" { String::new() } else { s }
}

/// Writes every field of `p` into a copy of `base` and fixes the CRC.
/// Bytes we do not model (colour, power mode, idle lighting extras) are kept.
pub fn encode(base: &[u8], p: &Profile) -> Result<Vec<u8>, String> {
    if base.len() != SECTOR_SIZE {
        return Err("bad sector size".into());
    }
    let mut out = base.to_vec();
    let interval = match p.rate {
        1000 => 1,
        500 => 2,
        250 => 4,
        125 => 8,
        _ => return Err("report rate".into()),
    };
    out[OFF_RATE] = interval;
    if p.dpi.is_empty() || p.dpi.len() > 5 {
        return Err("dpi stages".into());
    }
    for (i, &v) in p.dpi.iter().enumerate() {
        if !(DPI_MIN..=DPI_MAX).contains(&v) || v % DPI_STEP != 0 {
            return Err(format!("dpi {v}"));
        }
        out[OFF_DPI + i * 2..OFF_DPI + i * 2 + 2].copy_from_slice(&v.to_le_bytes());
    }
    for i in p.dpi.len()..5 {
        out[OFF_DPI + i * 2] = 0;
        out[OFF_DPI + i * 2 + 1] = 0;
    }
    let n = p.dpi.len() as u8;
    out[OFF_DPI_DEFAULT] = p.dpi_default.min(n - 1);
    out[OFF_DPI_SHIFT] = p.dpi_shift.min(n - 1);
    for (i, b) in p.buttons.iter().take(BUTTONS).enumerate() {
        out[OFF_BUTTONS + i * 4..OFF_BUTTONS + i * 4 + 4].copy_from_slice(&b.encode());
    }
    for (i, b) in p.gshift.iter().take(BUTTONS).enumerate() {
        out[OFF_GSHIFT + i * 4..OFF_GSHIFT + i * 4 + 4].copy_from_slice(&b.encode());
    }
    // Name: zero-filled so a shorter name leaves no tail; empty keeps erased flash.
    let name: Vec<u16> = p.name.trim().encode_utf16().take(NAME_MAX).collect();
    if name.is_empty() {
        out[OFF_NAME..OFF_NAME + NAME_BYTES].fill(0xff);
    } else {
        out[OFF_NAME..OFF_NAME + NAME_BYTES].fill(0);
        for (i, u) in name.iter().enumerate() {
            out[OFF_NAME + i * 2..OFF_NAME + i * 2 + 2].copy_from_slice(&u.to_le_bytes());
        }
    }
    // Lighting: only rewritten when it changed, so undecoded effects survive.
    // The active records and the power-save records are separate: earlier versions
    // copied the active effect into both, which kept the LEDs on while the mouse rested.
    let current = Lighting::decode(&base[OFF_LIGHT[0]..OFF_LIGHT[0] + 11]);
    if current != p.lighting {
        if let Some(rec) = p.lighting.encode() {
            for off in OFF_LIGHT {
                out[off..off + 11].copy_from_slice(&rec);
            }
        }
    }
    let idle: Option<[u8; 11]> = match p.idle_light.as_str() {
        "off" => Some([0; 11]),
        "factory" => Some(FACTORY_IDLE_LIGHT),
        "same" => {
            let mut rec = [0u8; 11];
            rec.copy_from_slice(&out[OFF_LIGHT[0]..OFF_LIGHT[0] + 11]);
            Some(rec)
        }
        _ => None,
    };
    if let Some(rec) = idle {
        if p.idle_light != decode_idle(base) || p.idle_light == "same" {
            for off in OFF_IDLE_LIGHT {
                out[off..off + 11].copy_from_slice(&rec);
            }
        }
    }
    // Power save has to start before the mouse switches itself off.
    let poweroff = u16le(base, OFF_POWEROFF);
    let max = if poweroff != 0 && poweroff != 0xffff { poweroff.clamp(POWERSAVE_MIN, POWERSAVE_MAX) } else { POWERSAVE_MAX };
    if u16le(base, OFF_POWERSAVE) != p.sleep_s {
        let sleep = p.sleep_s.clamp(POWERSAVE_MIN, max);
        out[OFF_POWERSAVE..OFF_POWERSAVE + 2].copy_from_slice(&sleep.to_le_bytes());
    }
    apply_crc(&mut out);
    Ok(out)
}

/// Directory (sector 0): 4-byte entries [sector be16, enabled, 0xff].
pub fn parse_directory(b: &[u8]) -> Vec<(u16, bool)> {
    b.chunks(4)
        .take_while(|c| c.len() == 4)
        .map(|c| (u16::from_be_bytes([c[0], c[1]]), c[2] == 1))
        .take_while(|(s, _)| *s != 0xffff && *s != 0)
        .collect()
}

pub fn set_directory_enabled(b: &[u8], sector: u16, enabled: bool) -> Option<Vec<u8>> {
    let mut out = b.to_vec();
    for i in (0..out.len().saturating_sub(4)).step_by(4) {
        let s = u16::from_be_bytes([out[i], out[i + 1]]);
        if s == 0xffff || s == 0 {
            break;
        }
        if s == sector {
            out[i + 2] = enabled as u8;
            apply_crc(&mut out);
            return Some(out);
        }
    }
    None
}

/// Macro sector: 0x40 delay(be16), 0x43 press(mods,key), 0x44 release, 0xff end.
pub fn encode_macro(steps: &[MacroStep]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for s in steps {
        match s {
            MacroStep::Delay { ms } => {
                let d = ms.to_be_bytes();
                out.extend_from_slice(&[0x40, d[0], d[1]]);
            }
            MacroStep::Down { key, mods } => out.extend_from_slice(&[0x43, *mods, *key]),
            MacroStep::Up { key, mods } => out.extend_from_slice(&[0x44, *mods, *key]),
        }
    }
    out.extend_from_slice(&[0xff, 0xff, 0xff]);
    if out.len() > SECTOR_SIZE - 2 {
        return Err("macro-too-long".into());
    }
    out.resize(SECTOR_SIZE, 0xff);
    // Every sector carries the CRC; memoryWriteEnd validates it.
    apply_crc(&mut out);
    Ok(out)
}

pub fn decode_macro(b: &[u8]) -> Vec<MacroStep> {
    let mut steps = vec![];
    let mut i = 0;
    while i + 3 <= b.len() {
        let (op, a, c) = (b[i], b[i + 1], b[i + 2]);
        match op {
            0x40 => steps.push(MacroStep::Delay { ms: u16::from_be_bytes([a, c]) }),
            0x43 => steps.push(MacroStep::Down { mods: a, key: c }),
            0x44 => steps.push(MacroStep::Up { mods: a, key: c }),
            _ => break,
        }
        i += 3;
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    /// Sector 2 of a real G502 X PLUS, identical to its factory ROM profile.
    fn factory() -> Vec<u8> {
        include_bytes!("../tests/fixtures/g502xplus_factory.bin").to_vec()
    }

    #[test]
    fn factory_decodes_and_crc_matches() {
        let b = factory();
        assert_eq!(b.len(), SECTOR_SIZE);
        assert!(crc_ok(&b));
        let p = decode(&b, 2, true, false);
        assert_eq!(p.rate, 500);
        assert_eq!(p.dpi, vec![800, 1200, 1600, 2400, 3200]);
        assert_eq!(p.dpi_default, 2);
        assert_eq!(p.buttons[0], Binding::Mouse { mask: 1 });
        assert_eq!(p.buttons[4], Binding::Special { code: 0x0b });
        assert_eq!(p.gshift[2], Binding::Key { mods: 1, key: 0x17 });
        assert_eq!(p.gshift[11], Binding::Consumer { usage: 0xea });
        assert_eq!(p.lighting.effect, "factory");
        assert_eq!(p.idle_light, "factory");
        assert_eq!(p.sleep_s, 60);
        assert_eq!(p.name, "");
    }

    #[test]
    fn idle_lighting_is_separate_from_active() {
        let b = factory();
        let mut p = decode(&b, 2, true, false);
        p.lighting = Lighting { effect: "static".into(), color: "#ff0000".into(), speed: 4000, brightness: 100 };
        // Changing the active effect must not touch the power-save records.
        let out = encode(&b, &p).unwrap();
        assert_eq!(&out[0xe6..0xfc], &b[0xe6..0xfc]);
        assert_eq!(decode(&out, 2, true, false).idle_light, "factory");
        // LEDs off while resting.
        p.idle_light = "off".into();
        p.sleep_s = 30;
        let out = encode(&b, &p).unwrap();
        assert!(crc_ok(&out));
        assert!(out[0xe6..0xfc].iter().all(|&x| x == 0));
        let q = decode(&out, 2, true, false);
        assert_eq!(q.idle_light, "off");
        assert_eq!(q.sleep_s, 30);
        assert_eq!(q.lighting.effect, "static");
        // A profile written by 1.0 (active effect copied into the idle slots) reads as "same".
        let mut old = b.clone();
        let rec: Vec<u8> = old[0xd0..0xdb].to_vec();
        old[0xe6..0xf1].copy_from_slice(&rec);
        old[0xf1..0xfc].copy_from_slice(&rec);
        apply_crc(&mut old);
        assert_eq!(decode(&old, 2, true, false).idle_light, "same");
    }

    #[test]
    fn static_brightness_survives_a_reload() {
        let b = factory();
        let mut p = decode(&b, 2, true, false);
        p.lighting = Lighting { effect: "static".into(), color: "#00c8ff".into(), speed: 4000, brightness: 40 };
        let out = encode(&b, &p).unwrap();
        let q = decode(&out, 2, true, false);
        assert_eq!(q.lighting.brightness, 40);
        // Re-encoding the decoded state gives the same bytes.
        assert_eq!(q.lighting.color, "#00c8ff");
        assert_eq!(encode(&out, &q).unwrap(), out);
        let again = Lighting { effect: "static".into(), color: q.lighting.color.clone(), speed: 4000, brightness: 40 }.encode().unwrap();
        assert_eq!(&again[..4], &out[0xd0..0xd4]);
    }

    #[test]
    fn roundtrip_is_byte_identical() {
        let b = factory();
        let p = decode(&b, 2, true, false);
        assert_eq!(encode(&b, &p).unwrap(), b);
    }

    #[test]
    fn edits_keep_crc_valid() {
        let b = factory();
        let mut p = decode(&b, 2, true, false);
        p.dpi = vec![550, 1200, 2000];
        p.dpi_default = 2;
        p.rate = 1000;
        p.name = "Valorant".into();
        p.buttons[9] = Binding::Key { mods: 0, key: 0x6f };
        p.lighting = Lighting { effect: "static".into(), color: "#00d1e0".into(), speed: 4000, brightness: 100 };
        let out = encode(&b, &p).unwrap();
        assert!(crc_ok(&out));
        let q = decode(&out, 2, true, false);
        assert_eq!(q.dpi, vec![550, 1200, 2000]);
        assert_eq!(q.rate, 1000);
        assert_eq!(q.name, "Valorant");
        assert_eq!(q.buttons[9], Binding::Key { mods: 0, key: 0x6f });
        assert_eq!(q.lighting.effect, "static");
        assert_eq!(&out[0xd0..0xd4], &[0x01, 0x00, 0xd1, 0xe0]);
    }

    #[test]
    fn directory_and_macro() {
        let mut d = vec![0xffu8; SECTOR_SIZE];
        d[..20].copy_from_slice(&hex("00 01 01 ff 00 02 01 ff 00 03 00 ff 00 04 00 ff 00 05 00 ff"));
        apply_crc(&mut d);
        assert_eq!(parse_directory(&d).len(), 5);
        let d2 = set_directory_enabled(&d, 3, true).unwrap();
        assert!(parse_directory(&d2)[2].1 && crc_ok(&d2));
        let steps = vec![
            MacroStep::Down { key: 0x04, mods: 0 },
            MacroStep::Delay { ms: 30 },
            MacroStep::Up { key: 0x04, mods: 0 },
        ];
        let m = encode_macro(&steps).unwrap();
        assert_eq!(decode_macro(&m), steps);
    }
}
