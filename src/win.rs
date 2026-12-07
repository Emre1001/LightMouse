//! Small Win32 helpers shared by the window and the tray process.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const TRAY_CLASS: &str = "LightMouseTray";
pub const UI_TITLE: &str = "LightMouse";
/// Tray window message: re-read config.json.
pub const WM_LM_RELOAD: u32 = WM_APP + 2;
/// Tray window message: a profile was switched in the window.
pub const WM_LM_PROFILE: u32 = WM_APP + 3;

pub fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

/// Returns false when another instance already holds `name`. The handle is leaked on purpose.
pub fn single_instance(name: &str) -> bool {
    unsafe {
        let n = wide(name);
        let h = CreateMutexW(null_mut(), 0, n.as_ptr());
        !(h.is_null() || GetLastError() == ERROR_ALREADY_EXISTS)
    }
}

pub fn find_tray() -> HWND {
    unsafe {
        let c = wide(TRAY_CLASS);
        FindWindowW(c.as_ptr(), std::ptr::null())
    }
}

pub fn post_tray(msg: u32, wparam: usize) {
    let h = find_tray();
    if !h.is_null() {
        unsafe { PostMessageW(h, msg, wparam, 0) };
    }
}

/// Brings the existing LightMouse window to the front. Returns false if there is none.
pub fn focus_ui() -> bool {
    unsafe {
        let t = wide(UI_TITLE);
        let mut h = FindWindowW(std::ptr::null(), t.as_ptr());
        // Skip the hidden tray window, which has no title.
        while !h.is_null() {
            let mut class = [0u16; 64];
            let n = GetClassNameW(h, class.as_mut_ptr(), 64);
            let name = String::from_utf16_lossy(&class[..n as usize]);
            if name != TRAY_CLASS {
                if IsIconic(h) != 0 {
                    ShowWindow(h, SW_RESTORE);
                }
                ShowWindow(h, SW_SHOW);
                SetForegroundWindow(h);
                return true;
            }
            h = FindWindowExW(null_mut(), h, std::ptr::null(), t.as_ptr());
        }
        false
    }
}

pub fn exe_path() -> String {
    std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn spawn_self(arg: Option<&str>) {
    use std::os::windows::process::CommandExt;
    const DETACHED: u32 = 0x0000_0008;
    let mut c = std::process::Command::new(exe_path());
    if let Some(a) = arg {
        c.arg(a);
    }
    let _ = c.creation_flags(DETACHED).spawn();
}

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

pub fn set_autostart(enabled: bool) {
    set_autostart_cmd(&exe_path(), enabled);
}

/// Autostart entry for `exe --tray` (or removes it).
pub fn set_autostart_cmd(exe: &str, enabled: bool) {
    unsafe {
        let mut key: HKEY = null_mut();
        let path = wide(RUN_KEY);
        if RegOpenKeyExW(HKEY_CURRENT_USER, path.as_ptr(), 0, KEY_SET_VALUE, &mut key) != 0 {
            return;
        }
        let name = wide("LightMouse");
        if enabled {
            let cmd = wide(&format!("\"{exe}\" --tray"));
            RegSetValueExW(key, name.as_ptr(), 0, REG_SZ, cmd.as_ptr() as *const u8, (cmd.len() * 2) as u32);
        } else {
            RegDeleteValueW(key, name.as_ptr());
        }
        RegCloseKey(key);
    }
}

fn reg_dword(path: &str, value: &str) -> Option<u32> {
    unsafe {
        let p = wide(path);
        let v = wide(value);
        let mut data: u32 = 0;
        let mut size = 4u32;
        let r = RegGetValueW(HKEY_CURRENT_USER, p.as_ptr(), v.as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut data as *mut u32 as *mut c_void, &mut size);
        (r == 0).then_some(data)
    }
}

/// True when the taskbar uses the light theme (for the tray icon colour).
pub fn taskbar_light() -> bool {
    reg_dword("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", "SystemUsesLightTheme") == Some(1)
}

pub fn apps_dark() -> bool {
    reg_dword("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", "AppsUseLightTheme") == Some(0)
}

/// File name (lower case) of the process that owns `hwnd`.
pub fn window_exe(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().map(|s| s.to_lowercase())
    }
}

/// "de", "tr" or "en" from the Windows display language.
pub fn system_lang() -> String {
    let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
    match id & 0x3ff {
        0x07 => "de".into(),
        0x1f => "tr".into(),
        _ => "en".into(),
    }
}

/// Visible top-level windows as (exe, title), one per exe.
pub fn running_apps() -> Vec<(String, String)> {
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let out = &mut *(lparam as *mut Vec<(String, String)>);
        if IsWindowVisible(hwnd) == 0 || !GetWindow(hwnd, GW_OWNER).is_null() {
            return 1;
        }
        let mut title = [0u16; 256];
        let n = GetWindowTextW(hwnd, title.as_mut_ptr(), 256);
        if n == 0 {
            return 1;
        }
        if let Some(exe) = window_exe(hwnd) {
            let skip = ["explorer.exe", "lightmouse.exe", "textinputhost.exe", "applicationframehost.exe", "shellexperiencehost.exe", "searchhost.exe", "startmenuexperiencehost.exe"];
            if !skip.contains(&exe.as_str()) && !out.iter().any(|(e, _)| *e == exe) {
                out.push((exe, String::from_utf16_lossy(&title[..n as usize])));
            }
        }
        1
    }
    let mut out: Vec<(String, String)> = vec![];
    unsafe { EnumWindows(Some(cb), &mut out as *mut _ as LPARAM) };
    out.sort();
    out
}

/// Matches the native title bar to the page theme (Windows 11; ignored on 10).
pub fn set_caption(hwnd: HWND, dark: bool, rgb: u32) {
    unsafe {
        let d: BOOL = dark as BOOL;
        DwmSetWindowAttribute(hwnd, 20, &d as *const _ as *const c_void, 4); // DWMWA_USE_IMMERSIVE_DARK_MODE
        // COLORREF is 0x00BBGGRR.
        let colorref = ((rgb & 0xff) << 16) | (rgb & 0xff00) | ((rgb >> 16) & 0xff);
        DwmSetWindowAttribute(hwnd, 35, &colorref as *const _ as *const c_void, 4); // DWMWA_CAPTION_COLOR
        let text: u32 = if dark { 0x00ededed } else { 0x001c1a1a };
        DwmSetWindowAttribute(hwnd, 36, &text as *const _ as *const c_void, 4); // DWMWA_TEXT_COLOR
    }
}

pub fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("ms-settings:")) {
        return;
    }
    unsafe {
        let op = wide("open");
        let u = wide(url);
        ShellExecuteW(null_mut(), op.as_ptr(), u.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL);
    }
}
