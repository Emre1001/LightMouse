//! Installer, uninstaller and portable mode, all inside the one exe.
//!
//! * `LightMouse-x.y.z-Setup.exe`: any file name containing "setup" installs
//!   this exe for the current user into %LOCALAPPDATA%\Programs\LightMouse, adds
//!   a Start menu entry and an entry under Settings > Apps. No admin rights.
//! * `lightmouse.exe --uninstall`: removes all of that again (Settings > Apps
//!   calls it).
//! * `--quiet` with either (or `lightmouse.exe --install --quiet`) skips every
//!   dialog, for scripts and package managers.
//! * Portable: a file name containing "portable", or a `LightMouse-data` folder
//!   next to the exe, keeps the settings in that folder instead of %APPDATA%.

use crate::win::{self, wide};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::time::Duration;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const UNINSTALL_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\LightMouse";
const PORTABLE_DIR: &str = "LightMouse-data";
const NO_WINDOW: u32 = 0x0800_0000;
const DETACHED: u32 = 0x0000_0008;

fn exe_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()))
        .unwrap_or_default()
}

fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(std::env::temp_dir)
}

pub fn is_setup_exe() -> bool {
    let n = exe_name();
    n.contains("setup") || n.contains("install")
}

/// Settings folder of the portable build, if this is one.
pub fn portable_dir() -> Option<PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = exe_dir().join(PORTABLE_DIR);
        (exe_name().contains("portable") || dir.is_dir()).then_some(dir)
    })
    .clone()
}

pub fn install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Programs").join("LightMouse")
}

/// "portable", "installed" or "standalone" (shown in the settings).
pub fn mode() -> &'static str {
    if portable_dir().is_some() {
        "portable"
    } else if exe_dir().eq(&install_dir()) {
        "installed"
    } else {
        "standalone"
    }
}

fn shortcut_path() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Microsoft\\Windows\\Start Menu\\Programs\\LightMouse.lnk")
}

// ---------------------------------------------------------------- strings

struct T {
    title: &'static str,
    ask: &'static str,
    done: &'static str,
    failed: &'static str,
    un_ask: &'static str,
    un_done: &'static str,
}

fn t() -> T {
    match win::system_lang().as_str() {
        "de" => T {
            title: "LightMouse Setup",
            ask: "LightMouse {v} für dieses Benutzerkonto installieren?\n\nZiel: {dir}\nEs gibt einen Eintrag im Startmenü. Administratorrechte sind nicht nötig.",
            done: "LightMouse ist installiert. Jetzt starten?",
            failed: "Die Installation ist fehlgeschlagen:\n{e}",
            un_ask: "LightMouse und seine Einstellungen entfernen?\n\nDie Einstellungen in der Maus selbst bleiben erhalten.",
            un_done: "LightMouse wurde entfernt.",
        },
        "tr" => T {
            title: "LightMouse Kurulum",
            ask: "LightMouse {v} bu kullanıcı hesabına kurulsun mu?\n\nHedef: {dir}\nBaşlat menüsüne bir kısayol eklenir. Yönetici izni gerekmez.",
            done: "LightMouse kuruldu. Şimdi başlatılsın mı?",
            failed: "Kurulum başarısız oldu:\n{e}",
            un_ask: "LightMouse ve ayarları kaldırılsın mı?\n\nFarenin kendi hafızasındaki ayarlar korunur.",
            un_done: "LightMouse kaldırıldı.",
        },
        _ => T {
            title: "LightMouse Setup",
            ask: "Install LightMouse {v} for this user account?\n\nTarget: {dir}\nA Start menu entry is added. No administrator rights needed.",
            done: "LightMouse is installed. Start it now?",
            failed: "Installation failed:\n{e}",
            un_ask: "Remove LightMouse and its settings?\n\nThe settings stored in the mouse itself are kept.",
            un_done: "LightMouse was removed.",
        },
    }
}

fn message(text: &str, title: &str, flags: u32) -> i32 {
    let tx = wide(text);
    let ti = wide(title);
    unsafe { MessageBoxW(null_mut(), tx.as_ptr(), ti.as_ptr(), flags | MB_SETFOREGROUND) }
}

// ---------------------------------------------------------------- install

pub fn install(quiet: bool) {
    let t = t();
    let dir = install_dir();
    let ask = t.ask.replace("{v}", env!("CARGO_PKG_VERSION")).replace("{dir}", &dir.to_string_lossy());
    if !quiet && message(&ask, t.title, MB_YESNO | MB_ICONQUESTION) != IDYES {
        return;
    }
    let target = dir.join("LightMouse.exe");
    match install_to(&dir, &target) {
        Ok(()) if quiet => {}
        Err(e) if quiet => {
            eprintln!("{e}");
            std::process::exit(1);
        }
        Ok(()) => {
            if message(t.done, t.title, MB_YESNO | MB_ICONINFORMATION) == IDYES {
                let _ = std::process::Command::new(&target).creation_flags(DETACHED).spawn();
            }
        }
        Err(e) => {
            message(&t.failed.replace("{e}", &e), t.title, MB_OK | MB_ICONERROR);
        }
    }
}

fn install_to(dir: &Path, target: &Path) -> Result<(), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if me != target {
        close_running();
        // The old version may need a moment to exit and release the file.
        let mut last = String::new();
        let copied = (0..25).any(|_| match std::fs::copy(&me, target) {
            Ok(_) => true,
            Err(e) => {
                last = e.to_string();
                std::thread::sleep(Duration::from_millis(200));
                false
            }
        });
        if !copied {
            return Err(last);
        }
    }
    let exe = target.to_string_lossy().into_owned();
    let size_kb = std::fs::metadata(target).map(|m| (m.len() / 1024) as u32).unwrap_or(0);
    write_uninstall_key(&exe, &dir.to_string_lossy(), size_kb);
    create_shortcut(&exe, &shortcut_path());
    // An existing autostart entry follows the exe to its new place.
    let cfg = crate::config::load();
    if cfg.autostart && cfg.tray {
        win::set_autostart_cmd(&exe, true);
    }
    Ok(())
}

/// Asks running LightMouse windows and the tray to exit.
fn close_running() {
    win::post_tray(WM_CLOSE, 0);
    let title = wide(win::UI_TITLE);
    unsafe {
        let mut h = FindWindowW(std::ptr::null(), title.as_ptr());
        while !h.is_null() {
            PostMessageW(h, WM_CLOSE, 0, 0);
            h = FindWindowExW(null_mut(), h, std::ptr::null(), title.as_ptr());
        }
    }
    std::thread::sleep(Duration::from_millis(400));
}

fn reg_set_str(key: HKEY, name: &str, value: &str) {
    let n = wide(name);
    let v = wide(value);
    unsafe { RegSetValueExW(key, n.as_ptr(), 0, REG_SZ, v.as_ptr() as *const u8, (v.len() * 2) as u32) };
}

fn reg_set_dword(key: HKEY, name: &str, value: u32) {
    let n = wide(name);
    unsafe { RegSetValueExW(key, n.as_ptr(), 0, REG_DWORD, &value as *const u32 as *const u8, 4) };
}

fn write_uninstall_key(exe: &str, dir: &str, size_kb: u32) {
    unsafe {
        let mut key: HKEY = null_mut();
        let path = wide(UNINSTALL_KEY);
        if RegCreateKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, std::ptr::null(), 0, KEY_SET_VALUE, std::ptr::null(), &mut key, null_mut()) != 0 {
            return;
        }
        reg_set_str(key, "DisplayName", "LightMouse");
        reg_set_str(key, "DisplayVersion", env!("CARGO_PKG_VERSION"));
        reg_set_str(key, "Publisher", "LightMouse");
        reg_set_str(key, "DisplayIcon", &format!("{exe},0"));
        reg_set_str(key, "InstallLocation", dir);
        reg_set_str(key, "UninstallString", &format!("\"{exe}\" --uninstall"));
        reg_set_str(key, "URLInfoAbout", "https://github.com/Emre1001/LightMouse");
        reg_set_dword(key, "NoModify", 1);
        reg_set_dword(key, "NoRepair", 1);
        reg_set_dword(key, "EstimatedSize", size_kb);
        RegCloseKey(key);
    }
}

/// PowerShell's WScript.Shell writes the .lnk; quotes are doubled for PowerShell.
fn create_shortcut(exe: &str, lnk: &Path) {
    let q = |s: &str| s.replace('\'', "''");
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.WorkingDirectory='{}';$s.Description='LightMouse';$s.Save()",
        q(&lnk.to_string_lossy()),
        q(exe),
        q(&Path::new(exe).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()),
    );
    let _ = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .creation_flags(NO_WINDOW)
        .status();
}

// ---------------------------------------------------------------- uninstall

pub fn uninstall(quiet: bool) {
    let t = t();
    if !quiet && message(t.un_ask, t.title, MB_YESNO | MB_ICONQUESTION) != IDYES {
        return;
    }
    close_running();
    win::set_autostart(false);
    let _ = std::fs::remove_file(shortcut_path());
    unsafe {
        let path = wide(UNINSTALL_KEY);
        RegDeleteTreeW(HKEY_CURRENT_USER, path.as_ptr());
    }
    if portable_dir().is_none() {
        let _ = std::fs::remove_dir_all(crate::config::dir());
        let _ = std::fs::remove_dir_all(crate::config::local_dir());
    }
    if !quiet {
        message(t.un_done, t.title, MB_OK | MB_ICONINFORMATION);
    }
    // A running exe cannot delete itself: a hidden cmd does it once we have exited.
    // Only the installed copy removes its own file; a portable exe stays where it is.
    let dir = exe_dir();
    if dir != install_dir() {
        return;
    }
    let me = win::exe_path();
    let cmd = format!("/c ping 127.0.0.1 -n 3 >nul & del /f /q \"{me}\" & rmdir /q \"{}\"", dir.to_string_lossy());
    let _ = std::process::Command::new("cmd.exe").raw_arg(cmd).current_dir(std::env::temp_dir()).creation_flags(NO_WINDOW | DETACHED).spawn();
}
