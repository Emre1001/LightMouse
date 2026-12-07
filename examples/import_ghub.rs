//! One-off: writes the user's G HUB settings into onboard profile 1.
#![allow(dead_code)]
#[path = "../src/hidpp.rs"] mod hidpp;
#[path = "../src/profile.rs"] mod profile;
#[path = "../src/device.rs"] mod device;
#[path = "../src/razer.rs"] mod razer;
#[path = "../src/win.rs"] #[allow(dead_code)] mod win;
use profile::{Binding, Lighting};
fn main() {
    let mut m = device::Mouse::open(0x0c, None).expect("open");
    let before = m.read_sector(1).unwrap();
    std::fs::write(std::env::args().nth(1).expect("backup path"), &before).unwrap();
    let mut p = profile::decode(&before, 1, true, false);
    p.dpi = vec![550, 1200, 2000, 2700, 3200];
    p.dpi_default = 2; // 2000
    p.dpi_shift = 0;   // 550
    p.rate = 1000;
    p.buttons[9] = Binding::Key { mods: 0, key: 0x6f };  // front DPI button -> F20
    p.buttons[10] = Binding::Key { mods: 0, key: 0x6e }; // rear DPI button  -> F19
    p.buttons[4] = Binding::Special { code: 0x07 };      // sniper -> DPI shift
    p.lighting = Lighting { effect: "factory".into(), color: "#38cdd8".into(), speed: 4000, brightness: 100 };
    m.write_profile(p).expect("write");
    m.set_current(1).expect("select");
    let after = m.read_sector(1).unwrap();
    let q = profile::decode(&after, 1, true, false);
    println!("crc={} dpi={:?} default={} shift={} rate={} b4={:?} b9={:?} b10={:?} light={}",
        profile::crc_ok(&after), q.dpi, q.dpi_default, q.dpi_shift, q.rate, q.buttons[4], q.buttons[9], q.buttons[10], q.lighting.effect);
    println!("current={}", m.current_profile().unwrap());
}
