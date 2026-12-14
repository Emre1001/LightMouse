//! Settings in %APPDATA%\LightMouse\config.json (portable: LightMouse-data next to
//! the exe). Mouse settings live on the mouse.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct AppRule {
    pub exe: String,
    pub profile: u16,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Config {
    pub theme: String,
    pub lang: String,
    pub tray: bool,
    pub autostart: bool,
    pub battery_warn: bool,
    pub auto_switch: bool,
    pub rules: Vec<AppRule>,
    /// Profile used when no rule matches (0 = leave as is).
    pub fallback_profile: u16,
    pub welcomed: bool,
    /// Tray icon shape: "battery" or "mouse". Both show the level without digits.
    pub tray_icon: String,
    /// Second tray icon with the battery of a supported 2.4 GHz headset.
    pub headset: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: "system".into(),
            lang: "system".into(),
            tray: true,
            autostart: false,
            battery_warn: true,
            auto_switch: true,
            rules: vec![],
            fallback_profile: 1,
            welcomed: false,
            tray_icon: "battery".into(),
            headset: true,
        }
    }
}

pub fn dir() -> PathBuf {
    if let Some(p) = crate::setup::portable_dir() {
        return p;
    }
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("LightMouse")
}

pub fn local_dir() -> PathBuf {
    if let Some(p) = crate::setup::portable_dir() {
        return p;
    }
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("LightMouse")
}

pub fn load() -> Config {
    std::fs::read(dir().join("config.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

pub fn save(c: &Config) -> std::io::Result<()> {
    let d = dir();
    std::fs::create_dir_all(&d)?;
    let tmp = d.join("config.json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(c).unwrap_or_default())?;
    std::fs::rename(tmp, d.join("config.json"))
}
