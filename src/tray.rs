//! The background tray process: battery in the icon, profile menu and
//! automatic profile switching per program. Pure Win32, no WebView, so it
//! stays at a few MB. Everything is event driven: a foreground-window hook,
//! HID++ notifications and a 5-minute battery timer. A supported 2.4 GHz
//! headset gets a second icon; its dongle sends no events, so it is read
//! once a minute (one GET_REPORT, no I/O when no dongle is plugged in).

use crate::config::{self, Config};
use crate::device::Device;
use crate::headset::{self, Headset};
use crate::hidpp::{event_number, feature as f, Error};
use crate::win::{self, wide};
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const SW_ID: u8 = 0x0d;
const WM_TRAY: u32 = WM_APP + 1;
const WM_STATE: u32 = WM_APP + 10;
const WM_HEADSET: u32 = WM_APP + 11;
const HEADSET_ID: u32 = 2;
const ID_OPEN: usize = 1;
const ID_QUIT: usize = 2;
const ID_PROFILE: usize = 100;
const TIMER_BATTERY: usize = 1;
const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
const NIN_SELECT_: u32 = WM_USER;
const NIN_KEYSELECT_: u32 = WM_USER + 1;

#[derive(Clone, Default)]
struct State {
    connected: bool,
    awake: bool,
    name: String,
    battery: Option<u8>,
    charging: bool,
    current: u16,
    /// (sector, name) of enabled profiles.
    profiles: Vec<(u16, String)>,
}

enum Cmd {
    Refresh,
    SetProfile(u16),
    Notify(Vec<u8>),
}

struct Ctx {
    state: Arc<Mutex<State>>,
    tx: Sender<Cmd>,
    cfg: Config,
    rule_active: bool,
    warned: u8,
    icon: HICON,
    headset: Arc<Mutex<Option<Headset>>>,
    hs_shown: bool,
    hs_warned: u8,
    hs_icon: HICON,
}

// Only touched from the UI thread; the handles inside are plain Win32 values.
unsafe impl Send for Ctx {}

static CTX: OnceLock<Mutex<Option<Ctx>>> = OnceLock::new();

fn with_ctx<R>(f: impl FnOnce(&mut Ctx) -> R) -> Option<R> {
    CTX.get()?.lock().ok()?.as_mut().map(f)
}

pub fn run() {
    if !win::single_instance("Local\\LightMouse.Tray") {
        return;
    }
    // Keeps the autostart entry pointing at this exe after it was moved or updated.
    let cfg = config::load();
    if cfg.autostart && cfg.tray {
        win::set_autostart(true);
    }
    unsafe {
        let hinst = GetModuleHandleW(null());
        let class = wide(win::TRAY_CLASS);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: hinst,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(0, class.as_ptr(), null(), 0, 0, 0, 0, 0, null_mut(), null_mut(), hinst, null());
        if hwnd.is_null() {
            return;
        }
        let state = Arc::new(Mutex::new(State::default()));
        let (tx, rx) = mpsc::channel::<Cmd>();
        {
            let state = state.clone();
            let notify_tx = tx.clone();
            let h = hwnd as usize;
            std::thread::spawn(move || device_thread(rx, notify_tx, state, h));
        }
        let hs = Arc::new(Mutex::new(None));
        {
            let hs = hs.clone();
            let h = hwnd as usize;
            std::thread::spawn(move || headset_thread(hs, h));
        }
        CTX.get_or_init(|| Mutex::new(None));
        *CTX.get().unwrap().lock().unwrap() = Some(Ctx {
            state,
            tx,
            cfg: config::load(),
            rule_active: false,
            warned: 0,
            icon: null_mut(),
            headset: hs,
            hs_shown: false,
            hs_warned: 0,
            hs_icon: null_mut(),
        });

        add_icon(hwnd);
        SetTimer(hwnd, TIMER_BATTERY, 5 * 60 * 1000, None);
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, null_mut(), Some(on_foreground), 0, 0, 0);
        // Re-registers the icon after Explorer restarts.
        let taskbar_created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        TASKBAR_CREATED.store(taskbar_created, std::sync::atomic::Ordering::Relaxed);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        remove_icon(hwnd);
    }
}

/// Reads the headset once a minute and tells the window when anything changed.
fn headset_thread(hs: Arc<Mutex<Option<Headset>>>, hwnd: usize) {
    loop {
        let now = headset::read();
        let changed = {
            let mut cur = hs.lock().unwrap();
            let changed = *cur != now;
            *cur = now;
            changed
        };
        if changed {
            unsafe { PostMessageW(hwnd as HWND, WM_HEADSET, 0, 0) };
        }
        std::thread::sleep(Duration::from_secs(60));
    }
}

static TASKBAR_CREATED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn device_thread(rx: Receiver<Cmd>, notify_tx: Sender<Cmd>, state: Arc<Mutex<State>>, hwnd: usize) {
    let post = || unsafe { PostMessageW(hwnd as HWND, WM_STATE, 0, 0) };
    let (raw_tx, raw_rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        while let Ok(r) = raw_rx.recv() {
            if notify_tx.send(Cmd::Notify(r)).is_err() {
                return;
            }
        }
    });
    let mut mouse: Option<Device> = None;
    let mut pending_profile: Option<u16> = None;
    loop {
        if mouse.is_none() {
            if let Ok(m) = Device::open(SW_ID, Some(raw_tx.clone())) {
                mouse = Some(m);
                refresh(&mut mouse, &state, &mut pending_profile);
                post();
            }
        }
        let wait = if mouse.is_none() { Duration::from_secs(20) } else { Duration::from_secs(24 * 3600) };
        let cmd = match rx.recv_timeout(wait) {
            Ok(c) => c,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        match cmd {
            Cmd::Refresh => refresh(&mut mouse, &state, &mut pending_profile),
            Cmd::SetProfile(s) => {
                pending_profile = Some(s);
                if let Some(m) = mouse.as_mut() {
                    match m.set_current(s) {
                        Ok(()) => {
                            pending_profile = None;
                            state.lock().unwrap().current = s;
                        }
                        Err(e) => handle_err(e, &mut mouse, &state),
                    }
                }
            }
            Cmd::Notify(r) => {
                let Some(m) = mouse.as_mut().and_then(|d| d.logi()) else { continue };
                if r.len() < 7 {
                    continue;
                }
                if r[0] == 0x10 && r[2] == 0x41 {
                    // Mouse woke up or went to sleep.
                    let awake = r[4] & 0x40 == 0;
                    state.lock().unwrap().awake = awake;
                    if awake {
                        refresh(&mut mouse, &state, &mut pending_profile);
                    }
                } else {
                    let battery = m.t.feature(f::UNIFIED_BATTERY).unwrap_or(0);
                    let onboard = m.t.feature(f::ONBOARD_PROFILES).unwrap_or(0);
                    let mut s = state.lock().unwrap();
                    if event_number(&r) != 0 {
                        // Not a battery or profile-changed event (e.g. DPI changed).
                    } else if battery != 0 && r[2] == battery {
                        s.battery = Some(r[4].min(100));
                        s.charging = matches!(r[6], 1..=3);
                    } else if onboard != 0 && r[2] == onboard {
                        s.current = u16::from_be_bytes([r[4], r[5]]);
                    }
                }
            }
        }
        post();
    }
}

fn handle_err(e: Error, mouse: &mut Option<Device>, state: &Arc<Mutex<State>>) {
    match e {
        // Asleep: the receiver is still there, the mouse will announce itself.
        Error::Timeout => state.lock().unwrap().awake = false,
        Error::Device(_) | Error::Protocol(_) => {}
        _ => {
            *mouse = None;
            let mut s = state.lock().unwrap();
            s.connected = false;
            s.awake = false;
        }
    }
}

fn refresh(mouse: &mut Option<Device>, state: &Arc<Mutex<State>>, pending: &mut Option<u16>) {
    let Some(m) = mouse.as_mut() else { return };
    let _ = m.ensure_onboard();
    if let Some(p) = pending.take() {
        let _ = m.set_current(p);
    }
    let result = (|| -> crate::hidpp::Result<State> {
        let st = m.status()?;
        let profiles = m.profile_names()?;
        Ok(State { connected: true, awake: true, name: st.name, battery: st.battery, charging: st.charging, current: st.current, profiles })
    })();
    match result {
        Ok(s) => *state.lock().unwrap() = s,
        Err(e) => {
            state.lock().unwrap().connected = true;
            handle_err(e, mouse, state);
        }
    }
}

unsafe extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    let Some(exe) = win::window_exe(hwnd) else { return };
    // Our own window or tray menu: keep the profile the game had, so it can be edited.
    if exe == "lightmouse.exe" || exe.starts_with("lightmouse") {
        return;
    }
    with_ctx(|c| {
        if !c.cfg.auto_switch || c.cfg.rules.is_empty() {
            return;
        }
        if let Some(rule) = c.cfg.rules.iter().find(|r| r.exe.eq_ignore_ascii_case(&exe)) {
            let current = c.state.lock().unwrap().current;
            if current != rule.profile {
                let _ = c.tx.send(Cmd::SetProfile(rule.profile));
            }
            c.rule_active = true;
        } else if c.rule_active {
            c.rule_active = false;
            if c.cfg.fallback_profile != 0 {
                let _ = c.tx.send(Cmd::SetProfile(c.cfg.fallback_profile));
            }
        }
    });
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            let event = (lparam & 0xffff) as u32;
            match event {
                WM_LBUTTONUP | NIN_SELECT_ | NIN_KEYSELECT_ => open_ui(),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_STATE => {
            update_icon(hwnd);
            0
        }
        WM_HEADSET => {
            update_headset_icon(hwnd);
            0
        }
        WM_TIMER => {
            with_ctx(|c| c.tx.send(Cmd::Refresh));
            0
        }
        m if m == win::WM_LM_RELOAD => {
            with_ctx(|c| c.cfg = config::load());
            update_icon(hwnd);
            update_headset_icon(hwnd);
            0
        }
        m if m == win::WM_LM_PROFILE => {
            with_ctx(|c| {
                c.state.lock().unwrap().current = wparam as u16;
                let _ = c.tx.send(Cmd::Refresh);
            });
            0
        }
        WM_SETTINGCHANGE => {
            // Taskbar theme may have changed.
            update_icon(hwnd);
            update_headset_icon(hwnd);
            0
        }
        WM_COMMAND => {
            let id = wparam & 0xffff;
            match id {
                ID_OPEN => open_ui(),
                ID_QUIT => {
                    DestroyWindow(hwnd);
                }
                id if id >= ID_PROFILE => {
                    with_ctx(|c| c.tx.send(Cmd::SetProfile((id - ID_PROFILE) as u16)));
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            remove_icon(hwnd);
            remove_headset_icon(hwnd);
            PostQuitMessage(0);
            0
        }
        m if m != 0 && m == TASKBAR_CREATED.load(std::sync::atomic::Ordering::Relaxed) => {
            add_icon(hwnd);
            with_ctx(|c| c.hs_shown = false);
            update_headset_icon(hwnd);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn open_ui() {
    if !win::focus_ui() {
        win::spawn_self(None);
    }
}

// ---------------------------------------------------------------- strings

struct Strings {
    open: &'static str,
    quit: &'static str,
    profile: &'static str,
    offline: &'static str,
    asleep: &'static str,
    charging: &'static str,
    low_title: &'static str,
    low_body: &'static str,
    hs_off: &'static str,
    hs_low_body: &'static str,
}

fn strings(lang: &str) -> Strings {
    let lang = if lang == "system" { win::system_lang() } else { lang.to_string() };
    match lang.as_str() {
        "de" => Strings {
            open: "LightMouse öffnen",
            quit: "Beenden",
            profile: "Profil",
            offline: "nicht verbunden",
            asleep: "im Ruhezustand",
            charging: "lädt",
            low_title: "Akku fast leer",
            low_body: "Deine {name} hat noch {} %. Zeit zum Laden.",
            hs_off: "aus oder lädt",
            hs_low_body: "Dein {name} hat noch {} %. Zeit zum Laden.",
        },
        "tr" => Strings {
            open: "LightMouse'u aç",
            quit: "Çıkış",
            profile: "Profil",
            offline: "bağlı değil",
            asleep: "uyku modunda",
            charging: "şarj oluyor",
            low_title: "Pil azaldı",
            low_body: "{name} faresinde %{} pil kaldı. Şarj etme zamanı.",
            hs_off: "kapalı veya şarjda",
            hs_low_body: "{name} kulaklığında %{} pil kaldı. Şarj etme zamanı.",
        },
        _ => Strings {
            open: "Open LightMouse",
            quit: "Quit",
            profile: "Profile",
            offline: "not connected",
            asleep: "asleep",
            charging: "charging",
            low_title: "Battery low",
            low_body: "Your {name} is at {} %. Time to charge.",
            hs_off: "off or charging",
            hs_low_body: "Your {name} is at {} %. Time to charge.",
        },
    }
}

// ---------------------------------------------------------------- icon + menu

fn tooltip(s: &State, t: &Strings) -> String {
    let name = if s.name.is_empty() { "LightMouse".to_string() } else { s.name.clone() };
    if !s.connected {
        return format!("LightMouse · {}", t.offline);
    }
    match s.battery {
        Some(b) if s.charging => format!("{name} · {b} % · {}", t.charging),
        Some(b) => format!("{name} · {b} %"),
        None if !s.awake => format!("{name} · {}", t.asleep),
        None => name,
    }
}

fn headset_tooltip(h: &Headset, t: &Strings) -> String {
    match h.battery {
        Some(b) if h.connected => format!("{} · {b} %", h.name),
        _ if h.connected => h.name.clone(),
        _ => format!("{} · {}", h.name, t.hs_off),
    }
}

fn copy_wide(dst: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    dst[..w.len()].copy_from_slice(&w);
    dst[w.len()] = 0;
}

fn nid(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut n: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    n.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = 1;
    n
}

unsafe fn add_icon(hwnd: HWND) {
    let mut n = nid(hwnd);
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    n.uCallbackMessage = WM_TRAY;
    n.hIcon = make_icon(None, false, false, battery_style());
    copy_wide(&mut n.szTip, "LightMouse");
    Shell_NotifyIconW(NIM_ADD, &n);
    n.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    Shell_NotifyIconW(NIM_SETVERSION, &n);
    with_ctx(|c| {
        if !c.icon.is_null() {
            DestroyIcon(c.icon);
        }
        c.icon = n.hIcon;
    });
}

unsafe fn remove_icon(hwnd: HWND) {
    let n = nid(hwnd);
    Shell_NotifyIconW(NIM_DELETE, &n);
}

unsafe fn update_icon(hwnd: HWND) {
    let Some((s, lang, warn, warned, style)) =
        with_ctx(|c| (c.state.lock().unwrap().clone(), c.cfg.lang.clone(), c.cfg.battery_warn, c.warned, c.cfg.tray_icon == "battery"))
    else {
        return;
    };
    let t = strings(&lang);
    let mut n = nid(hwnd);
    n.uFlags = NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    n.hIcon = make_icon(if s.connected { s.battery } else { None }, s.charging, s.connected, style);
    copy_wide(&mut n.szTip, &tooltip(&s, &t));
    // Low-battery balloon, once at 15 % and once at 5 %.
    let mut new_warned = warned;
    if let (Some(b), false) = (s.battery, s.charging) {
        let level = if b <= 5 { 2 } else if b <= 15 { 1 } else { 0 };
        if level > warned && warn {
            n.uFlags |= NIF_INFO;
            n.dwInfoFlags = NIIF_WARNING;
            copy_wide(&mut n.szInfoTitle, t.low_title);
            let name = if s.name.is_empty() { "Maus".to_string() } else { s.name.clone() };
            copy_wide(&mut n.szInfo, &t.low_body.replace("{name}", &name).replace("{}", &b.to_string()));
        }
        new_warned = level;
    } else if s.charging {
        new_warned = 0;
    }
    Shell_NotifyIconW(NIM_MODIFY, &n);
    with_ctx(|c| {
        if !c.icon.is_null() {
            DestroyIcon(c.icon);
        }
        c.icon = n.hIcon;
        c.warned = new_warned;
    });
}

unsafe fn remove_headset_icon(hwnd: HWND) {
    let mut n = nid(hwnd);
    n.uID = HEADSET_ID;
    Shell_NotifyIconW(NIM_DELETE, &n);
}

/// Shows, updates or removes the headset icon; warns once at 15 % and at 5 %.
unsafe fn update_headset_icon(hwnd: HWND) {
    let Some((h, enabled, shown, lang, warn, warned)) = with_ctx(|c| {
        (c.headset.lock().unwrap().clone(), c.cfg.headset, c.hs_shown, c.cfg.lang.clone(), c.cfg.battery_warn, c.hs_warned)
    }) else {
        return;
    };
    let Some(h) = h.filter(|_| enabled) else {
        if shown {
            remove_headset_icon(hwnd);
            with_ctx(|c| c.hs_shown = false);
        }
        return;
    };
    let t = strings(&lang);
    let mut n = nid(hwnd);
    n.uID = HEADSET_ID;
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    n.uCallbackMessage = WM_TRAY;
    let level = if h.connected { h.battery } else { None };
    let size = GetSystemMetrics(SM_CXSMICON).max(16) as usize;
    let px = if battery_style() { battery_pixels(size, level, false, h.connected, Glyph::Headset) } else { headset_pixels(size, level, h.connected) };
    n.hIcon = pixels_to_icon(size, &px);
    copy_wide(&mut n.szTip, &headset_tooltip(&h, &t));
    let mut new_warned = warned;
    if let (Some(b), true) = (h.battery, h.connected) {
        let lvl = if b <= 5 { 2 } else if b <= 15 { 1 } else { 0 };
        if lvl > warned && warn {
            n.uFlags |= NIF_INFO;
            n.dwInfoFlags = NIIF_WARNING;
            copy_wide(&mut n.szInfoTitle, t.low_title);
            copy_wide(&mut n.szInfo, &t.hs_low_body.replace("{name}", &h.name).replace("{}", &b.to_string()));
        }
        new_warned = lvl;
    }
    if shown {
        Shell_NotifyIconW(NIM_MODIFY, &n);
    } else {
        Shell_NotifyIconW(NIM_ADD, &n);
        n.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &n);
    }
    with_ctx(|c| {
        if !c.hs_icon.is_null() {
            DestroyIcon(c.hs_icon);
        }
        c.hs_icon = n.hIcon;
        c.hs_shown = true;
        c.hs_warned = new_warned;
    });
}

unsafe fn show_menu(hwnd: HWND) {
    let Some((s, lang, hs)) = with_ctx(|c| (c.state.lock().unwrap().clone(), c.cfg.lang.clone(), c.headset.lock().unwrap().clone())) else { return };
    let t = strings(&lang);
    let menu = CreatePopupMenu();
    let header = wide(&tooltip(&s, &t));
    AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, header.as_ptr());
    if let Some(h) = &hs {
        let line = wide(&headset_tooltip(h, &t));
        AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, line.as_ptr());
    }
    if s.connected && !s.profiles.is_empty() {
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        for (i, (sector, name)) in s.profiles.iter().enumerate() {
            let label = if name.is_empty() { format!("{} {}", t.profile, i + 1) } else { format!("{} {} · {}", t.profile, i + 1, name) };
            let w = wide(&label);
            let flags = MF_STRING | if *sector == s.current { MF_CHECKED } else { 0 };
            AppendMenuW(menu, flags, ID_PROFILE + *sector as usize, w.as_ptr());
        }
    }
    AppendMenuW(menu, MF_SEPARATOR, 0, null());
    let open = wide(t.open);
    let quit = wide(t.quit);
    AppendMenuW(menu, MF_STRING, ID_OPEN, open.as_ptr());
    SetMenuDefaultItem(menu, ID_OPEN as u32, 0);
    AppendMenuW(menu, MF_STRING, ID_QUIT, quit.as_ptr());
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, null());
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
}

fn battery_style() -> bool {
    with_ctx(|c| c.cfg.tray_icon == "battery").unwrap_or(true)
}

/// Signed distance to a rounded rectangle centred on (cx, cy) with half size (hx, hy).
fn rrect(fx: f32, fy: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (fx - cx).abs() - (hx - r);
    let qy = (fy - cy).abs() - (hy - r);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

/// Tray icon: either a battery or a mouse outline, filled up to the battery
/// level. No digits. Anti-aliased with signed distance fields, crisp at every DPI.
unsafe fn make_icon(level: Option<u8>, charging: bool, connected: bool, battery: bool) -> HICON {
    let size = GetSystemMetrics(SM_CXSMICON).max(16) as usize;
    let px = if battery { battery_pixels(size, level, charging, connected, Glyph::Mouse) } else { mouse_pixels(size, level, charging, connected) };
    pixels_to_icon(size, &px)
}

fn colors(level: Option<u8>, charging: bool) -> ([f32; 3], [f32; 3]) {
    let light = win::taskbar_light();
    let ink: [f32; 3] = if light { [24.0, 26.0, 30.0] } else { [240.0, 242.0, 245.0] };
    // Single colour like Windows' own icons; red only when the battery is low.
    let fill: [f32; 3] = match level {
        Some(b) if b <= 15 && !charging => [232.0, 72.0, 72.0],
        _ => ink,
    };
    (ink, fill)
}

/// Premultiplied BGRA.
fn pixel(c: [f32; 3], a: f32) -> u32 {
    let pa = (a * 255.0) as u32;
    let ch = |v: f32| ((v * a) as u32).min(255);
    (pa << 24) | (ch(c[0]) << 16) | (ch(c[1]) << 8) | ch(c[2])
}

#[derive(Clone, Copy, PartialEq)]
enum Glyph {
    Mouse,
    Headset,
}

/// Windows 11 style: a thin, single-colour battery over the whole width, and a
/// small device badge (mouse or headset) cut into its lower left corner with a
/// clear gap around it, like the badges on Windows' own tray icons. The badge
/// tells the mouse and headset icons apart without squeezing the battery.
fn battery_pixels(size: usize, level: Option<u8>, charging: bool, connected: bool, glyph: Glyph) -> Vec<u32> {
    let n = size as f32;
    let (ink, fill) = colors(level, charging);
    let stroke = (n / 16.0).max(1.0);
    let gap = (n / 16.0).max(1.0);
    // Battery body and cap.
    let cap_w = (n * 0.08).max(1.4);
    let (bl, br) = (n * 0.06, n - cap_w - n * 0.03);
    let (hx, hy) = ((br - bl) / 2.0, n * 0.23);
    let (cx, cy) = (bl + hx, n * 0.34);
    let r = (n * 0.11).max(1.5);
    let frac = level.map(|b| (b as f32 / 100.0).clamp(0.0, 1.0).max(0.08)).unwrap_or(0.0);
    let inner_l = cx - hx + stroke + gap;
    let inner_r = cx + hx - stroke - gap;
    let fill_r = inner_l + (inner_r - inner_l) * frac;
    // Badge in the lower left corner, big enough to read at 16 px; the crop
    // around it is one pixel wider than the badge.
    let (bx, by, br_) = match glyph {
        Glyph::Mouse => (n * 0.2, n * 0.72, n * 0.25),
        Glyph::Headset => (n * 0.27, n * 0.74, n * 0.28),
    };
    let alpha = if connected { 1.0 } else { 0.45 };
    let mut px = vec![0u32; size * size];
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = rrect(fx, fy, cx, cy, hx, hy, r);
            let ring = (0.5 - ((d + stroke / 2.0).abs() - stroke / 2.0)).clamp(0.0, 1.0);
            let capd = rrect(fx, fy, cx + hx + cap_w / 2.0, cy, cap_w / 2.0, hy * 0.42, cap_w * 0.4);
            let cap = if fx > cx + hx { (0.5 - capd).clamp(0.0, 1.0) } else { 0.0 };
            let inside = (-(d + stroke + gap) + 0.5).clamp(0.0, 1.0);
            let body = if level.is_some() { inside * ((fill_r - fx) + 0.5).clamp(0.0, 1.0) } else { 0.0 };
            // Clear the battery around the badge (the "crop").
            let bd = rrect(fx, fy, bx, by, br_, br_, br_ * 0.6);
            let keep = (bd - gap + 0.5).clamp(0.0, 1.0);
            let battery_line = ring.max(cap) * keep;
            let body = body * keep;
            let sign = match glyph {
                Glyph::Mouse => {
                    // Mouse from above: a pill with a wheel slit.
                    let (mhx, mhy) = (n * 0.15, n * 0.25);
                    let md = rrect(fx, fy, bx, by, mhx, mhy, mhx);
                    let outline = (0.5 - ((md + stroke / 2.0).abs() - stroke / 2.0)).clamp(0.0, 1.0);
                    let slit = if (fx - bx).abs() < stroke / 2.0 + 0.5 && fy > by - mhy && fy < by - mhy * 0.25 {
                        (0.5 - ((fx - bx).abs() - stroke / 2.0)).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    outline.max(slit)
                }
                Glyph::Headset => {
                    // Headband arc and two solid ear cups, wider than the band.
                    let (hcy, hr) = (by - n * 0.03, n * 0.19);
                    let dist = ((fx - bx).powi(2) + (fy - hcy).powi(2)).sqrt();
                    let band = if fy <= hcy + 0.5 { (0.5 - ((dist - hr).abs() - stroke / 2.0)).clamp(0.0, 1.0) } else { 0.0 };
                    let cup = |ccx: f32| (0.5 - rrect(fx, fy, ccx, hcy + n * 0.1, n * 0.08, n * 0.13, n * 0.06)).clamp(0.0, 1.0);
                    band.max(cup(bx - hr)).max(cup(bx + hr))
                }
            };
            let line = battery_line.max(sign) * alpha;
            let a = line.max(body);
            if a > 0.0 {
                px[y * size + x] = pixel(if body > line { fill } else { ink }, a);
            }
        }
    }
    px
}

/// Headphones: a headband and two ear cups that fill up with the battery level.
fn headset_pixels(size: usize, level: Option<u8>, connected: bool) -> Vec<u32> {
    let n = size as f32;
    let (ink, fill) = colors(level, false);
    let stroke = (n / 12.0).max(1.4);
    let alpha = if connected { 1.0 } else { 0.45 };
    let (cx, band_cy, band_r) = (n / 2.0, n * 0.54, n * 0.37);
    let (cup_hx, cup_hy, cup_cy) = (n * 0.17, n * 0.23, n * 0.68);
    let cups = [cx - band_r + cup_hx * 0.35, cx + band_r - cup_hx * 0.35];
    let frac = level.map(|b| (b as f32 / 100.0).clamp(0.0, 1.0).max(0.12)).unwrap_or(0.0);
    let gap = 0.0;
    let inner_top = cup_cy - cup_hy + stroke + gap;
    let inner_bottom = cup_cy + cup_hy - stroke - gap;
    let fill_top = inner_bottom - (inner_bottom - inner_top) * frac;
    let mut px = vec![0u32; size * size];
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // Upper half of a ring for the headband, down to the cups.
            let dist = ((fx - cx).powi(2) + (fy - band_cy).powi(2)).sqrt();
            let band = if fy <= band_cy + 0.5 { (0.5 - ((dist - band_r).abs() - stroke / 2.0)).clamp(0.0, 1.0) } else { 0.0 };
            let mut ring: f32 = band;
            let mut body: f32 = 0.0;
            for &ccx in &cups {
                let d = rrect(fx, fy, ccx, cup_cy, cup_hx, cup_hy, cup_hx * 0.8);
                ring = ring.max((0.5 - ((d + stroke / 2.0).abs() - stroke / 2.0)).clamp(0.0, 1.0));
                let inside = (-(d + stroke + gap) + 0.5).clamp(0.0, 1.0);
                body = body.max(inside * ((fy - fill_top) + 0.5).clamp(0.0, 1.0));
            }
            let line = ring * alpha;
            let body = if level.is_some() { body } else { 0.0 };
            let a = line.max(body);
            if a > 0.0 {
                px[y * size + x] = pixel(if body > line { fill } else { ink }, a);
            }
        }
    }
    px
}

/// A mouse outline whose body fills up with the battery level.
fn mouse_pixels(size: usize, level: Option<u8>, charging: bool, connected: bool) -> Vec<u32> {
    let n = size as f32;
    let (ink, fill) = colors(level, charging);
    let (cx, cy) = (n / 2.0, n / 2.0);
    let (hx, hy) = (n * 0.29, n * 0.45);
    let r = hx;
    let stroke = (n / 14.0).max(1.25);
    let gap = (n / 16.0).max(1.0);
    let frac = level.map(|b| b as f32 / 100.0).unwrap_or(0.0);
    let inner_top = cy - hy + stroke + gap;
    let inner_bottom = cy + hy - stroke - gap;
    let fill_top = inner_bottom - (inner_bottom - inner_top) * frac;
    let outline_alpha = if connected { 1.0 } else { 0.45 };
    let mut px = vec![0u32; size * size];
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = rrect(fx, fy, cx, cy, hx, hy, r);
            let ring = (0.5 - ((d + stroke / 2.0).abs() - stroke / 2.0)).clamp(0.0, 1.0) * outline_alpha;
            // Wheel slit: short line from the top edge down the middle.
            let slit = if (fx - cx).abs() < stroke / 2.0 + 0.5 && fy > cy - hy && fy < cy - hy * 0.35 {
                (0.5 - ((fx - cx).abs() - stroke / 2.0)).clamp(0.0, 1.0) * outline_alpha
            } else {
                0.0
            };
            let inside = (-(d + stroke + gap) + 0.5).clamp(0.0, 1.0);
            let level_a = ((fy - fill_top) + 0.5).clamp(0.0, 1.0);
            let body = if level.is_some() { inside * level_a } else { 0.0 };
            let line = ring.max(slit);
            let a = line.max(body);
            if a <= 0.0 {
                continue;
            }
            px[y * size + x] = pixel(if body > line { fill } else { ink }, a);
        }
    }
    px
}

unsafe fn pixels_to_icon(size: usize, px: &[u32]) -> HICON {
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = size as i32;
    bi.bmiHeader.biHeight = -(size as i32);
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    let mut bits: *mut std::ffi::c_void = null_mut();
    let hdc = GetDC(null_mut());
    let color = CreateDIBSection(hdc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    ReleaseDC(null_mut(), hdc);
    if color.is_null() || bits.is_null() {
        return null_mut();
    }
    std::ptr::copy_nonoverlapping(px.as_ptr(), bits as *mut u32, px.len());
    let mask = CreateBitmap(size as i32, size as i32, 1, 1, null());
    let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
    let icon = CreateIconIndirect(&info);
    DeleteObject(color);
    DeleteObject(mask);
    icon
}
