//! Read-only probe: lists HID++ features and dumps the onboard memory.
#![allow(dead_code)]
#[path = "../src/hidpp.rs"]
mod hidpp;
use hidpp::*;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ")
}

fn main() -> Result<()> {
    let mut t = Transport::open(0x0c, None)?;
    println!("pid {:04x} wired {} index {}", t.product_id, t.wired, t.index);
    // Feature set (0x0001): enumerate every feature.
    let fs = t.feature(0x0001)?;
    let count = t.request(fs, 0x00, &[])?[4];
    println!("{count} features");
    for i in 1..=count {
        let r = t.request(fs, 0x10, &[i])?;
        println!("  [{i:2}] 0x{:02x}{:02x} type {:02x} ver {}", r[4], r[5], r[6], r[7]);
    }
    // Name
    if let Ok(name_len) = t.call(feature::DEVICE_NAME, 0x00, &[]) {
        let n = name_len[4] as usize;
        let mut name = vec![];
        while name.len() < n {
            let r = t.call(feature::DEVICE_NAME, 0x10, &[name.len() as u8])?;
            name.extend_from_slice(&r[4..20]);
        }
        name.truncate(n);
        println!("name: {}", String::from_utf8_lossy(&name));
    }
    if let Ok(b) = t.call(feature::UNIFIED_BATTERY, 0x10, &[]) {
        println!("battery: {}", hex(&b[4..10]));
    }
    // Onboard profiles
    let info = t.call(feature::ONBOARD_PROFILES, 0x00, &[])?;
    println!("onboard info: {}", hex(&info[4..20]));
    let mode = t.call(feature::ONBOARD_PROFILES, 0x20, &[])?;
    println!("mode: {}", mode[4]);
    let cur = t.call(feature::ONBOARD_PROFILES, 0x40, &[])?;
    println!("current: {}", hex(&cur[4..8]));
    let sector_count = info[10] as u16;
    let sector_size = ((info[11] as usize) << 8) | info[12] as usize;
    let out = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    std::fs::create_dir_all(&out).ok();
    for s in 0..sector_count.max(1) {
        let mut buf = vec![0u8; sector_size];
        let mut off = 0usize;
        let mut ok = true;
        while off < sector_size {
            let o = off.min(sector_size - 16);
            match t.call(feature::ONBOARD_PROFILES, 0x50, &[(s >> 8) as u8, s as u8, (o >> 8) as u8, o as u8]) {
                Ok(r) => buf[o..o + 16].copy_from_slice(&r[4..20]),
                Err(e) => {
                    println!("sector {s}: {e}");
                    ok = false;
                    break;
                }
            }
            off += 16;
        }
        if ok {
            std::fs::write(format!("{out}/sector{s:02}.bin"), &buf).unwrap();
            println!("sector {s:2}: {}", hex(&buf[..32]));
        }
    }
    // ROM sectors (0x01xx) hold the factory defaults.
    for s in [0x0100u16, 0x0101] {
        let r = t.call(feature::ONBOARD_PROFILES, 0x50, &[(s >> 8) as u8, s as u8, 0, 0]);
        println!("rom {s:04x}: {:?}", r.map(|r| hex(&r[4..20])));
    }
    // RGB effects info
    if let Ok(r) = t.call(feature::RGB_EFFECTS, 0x00, &[0xff, 0xff, 0x00]) {
        println!("rgb info: {}", hex(&r[4..20]));
        let zones = r[6];
        for z in 0..zones {
            let zr = t.call(feature::RGB_EFFECTS, 0x00, &[z, 0xff, 0x00])?;
            println!(" zone {z}: {}", hex(&zr[4..20]));
            for e in 0..zr[7] {
                let er = t.call(feature::RGB_EFFECTS, 0x00, &[z, e, 0x00])?;
                println!("   eff {e}: {}", hex(&er[4..20]));
            }
        }
    }
    // Reprogrammable controls
    if let Ok(r) = t.call(feature::REPROG_CONTROLS, 0x00, &[]) {
        for i in 0..r[4] {
            let c = t.call(feature::REPROG_CONTROLS, 0x10, &[i])?;
            println!(" ctrl {i}: {}", hex(&c[4..13]));
        }
    }
    if let Ok(r) = t.call(feature::EXTENDED_DPI, 0x50, &[0]) {
        println!("dpi now: {}", hex(&r[4..16]));
    }
    if let Ok(r) = t.call(feature::EXTENDED_REPORT_RATE, 0x10, &[1]) {
        println!("rates: {}", hex(&r[4..8]));
    }
    Ok(())
}
