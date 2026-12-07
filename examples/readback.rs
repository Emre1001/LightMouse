#![allow(dead_code)]
#[path = "../src/hidpp.rs"] mod hidpp;
#[path = "../src/profile.rs"] mod profile;
#[path = "../src/device.rs"] mod device;
#[path = "../src/razer.rs"] mod razer;
#[path = "../src/win.rs"] #[allow(dead_code)] mod win;
fn main() {
    let mut m = device::Mouse::open(0x0c, None).expect("open");
    let st = m.status().unwrap();
    println!("onboard={} current={} dpi_now={} battery={:?}", st.onboard, st.current, st.dpi_now, st.battery);
    for s in 1..=2u16 {
        let b = m.read_sector(s).unwrap();
        let p = profile::decode(&b, s, true, false);
        println!("P{s} crc={} name={:?} rate={} dpi={:?} def={} light={:?} raw_light={:02x?}", profile::crc_ok(&b), p.name, p.rate, p.dpi, p.dpi_default, p.lighting, &b[0xd0..0xdb]);
    }
}
