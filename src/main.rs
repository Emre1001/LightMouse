//! LightMouse: a lightweight control panel for the Logitech G502 X PLUS.
//!
//! `lightmouse.exe`          opens the settings window (WebView2, exits on close)
//! `lightmouse.exe --tray`   runs the tiny background tray (battery, profile switching)
//!
//! HID++ protocol knowledge is ported from OpenMouse (AGPL-3.0) and libratbag.
#![windows_subsystem = "windows"]

mod config;
mod device;
mod hidpp;
mod profile;
mod tray;
mod ui;
mod win;

fn main() {
    if std::env::args().any(|a| a == "--tray") {
        tray::run();
    } else {
        ui::run();
    }
}
