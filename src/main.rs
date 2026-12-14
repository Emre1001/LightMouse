//! LightMouse: a lightweight control panel for the Logitech G502 X PLUS and
//! the Razer Viper V3 family.
//!
//! `lightmouse.exe`              opens the settings window (WebView2, exits on close)
//! `lightmouse.exe --tray`       runs the tiny background tray (battery, profile switching)
//! `lightmouse.exe --uninstall`  removes an installed copy
//! `LightMouse-*-Setup.exe`      installs itself for the current user (see setup.rs)
//! `--install` / `--quiet`       install by flag / without dialogs
//!
//! HID++ protocol knowledge is ported from OpenMouse (AGPL-3.0) and libratbag.
#![windows_subsystem = "windows"]

mod config;
mod device;
mod headset;
mod hidpp;
mod profile;
mod razer;
mod setup;
mod tray;
mod ui;
mod win;

fn main() {
    let has = |flag: &str| std::env::args().any(|a| a == flag);
    if has("--uninstall") {
        setup::uninstall(has("--quiet"));
    } else if has("--tray") {
        tray::run();
    } else if has("--install") || setup::is_setup_exe() {
        setup::install(has("--quiet"));
    } else {
        ui::run();
    }
}
