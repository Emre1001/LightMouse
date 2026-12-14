//! The settings window: a WebView2 page, an IPC bridge and a device worker thread.
//! The window exists only while it is open; closing it ends this process.

use crate::config::{self, Config};
use crate::device::Device;
use crate::hidpp::{self, event_number, feature as f, Error};
use crate::profile::Profile;
use crate::win;
use serde_json::{json, Value};
use std::borrow::Cow;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::WindowExtWindows;
use tao::window::{Icon, WindowBuilder};
use wry::http::{header::CONTENT_TYPE, Request, Response};
use wry::{WebContext, WebViewBuilder};

/// Software id for HID++ requests from the window (the tray uses another one).
const SW_ID: u8 = 0x0b;

macro_rules! assets {
    ($($path:literal => $mime:literal),* $(,)?) => {
        fn asset(path: &str) -> Option<(&'static [u8], &'static str)> {
            match path {
                $($path => Some((include_bytes!(concat!("../ui/", $path)), $mime)),)*
                _ => None,
            }
        }
    };
}

assets! {
    "index.html" => "text/html; charset=utf-8",
    "app.css" => "text/css",
    "motion.css" => "text/css",
    "language-picker.css" => "text/css",
    "theme-init.js" => "text/javascript",
    "i18n.js" => "text/javascript",
    "motion.js" => "text/javascript",
    "language-picker.js" => "text/javascript",
    "keys.js" => "text/javascript",
    "mouse.js" => "text/javascript",
    "app.js" => "text/javascript",
    "locales/de.js" => "text/javascript",
    "locales/en.js" => "text/javascript",
    "locales/tr.js" => "text/javascript",
}

enum UserEvent {
    Ipc(String),
    Js(String),
    Show,
}

enum Work {
    Cmd { id: u64, cmd: String, args: Value },
    Notify(Vec<u8>),
}

pub fn run() {
    if !win::single_instance("Local\\LightMouse.UI") {
        win::focus_ui();
        return;
    }
    let mut cfg = config::load();
    if cfg.tray && win::find_tray().is_null() {
        win::spawn_self(Some("--tray"));
    }

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let icon = load_icon();
    let window = WindowBuilder::new()
        .with_title(win::UI_TITLE)
        .with_inner_size(LogicalSize::new(1200.0, 780.0))
        .with_min_inner_size(LogicalSize::new(880.0, 600.0))
        .with_visible(false)
        .with_window_icon(icon)
        .build(&event_loop)
        .expect("window");
    let hwnd = window.hwnd() as windows_sys::Win32::Foundation::HWND;
    let dark = match cfg.theme.as_str() {
        "dark" => true,
        "light" => false,
        _ => win::apps_dark(),
    };
    win::set_caption(hwnd, dark, if dark { 0x0e1013 } else { 0xf3f4f6 });

    let (work_tx, work_rx) = mpsc::channel::<Work>();
    {
        let proxy = proxy.clone();
        let notify_tx = work_tx.clone();
        std::thread::spawn(move || worker(work_rx, notify_tx, proxy));
    }

    let mut ctx = WebContext::new(Some(config::local_dir().join("WebView2")));
    let ipc_proxy = proxy.clone();
    let webview = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_custom_protocol("lm".into(), |_id, req: Request<Vec<u8>>| {
            let path = req.uri().path().trim_start_matches('/');
            let path = if path.is_empty() { "index.html" } else { path };
            match asset(path) {
                Some((body, mime)) => Response::builder()
                    .header(CONTENT_TYPE, mime)
                    .header("Cache-Control", "no-store")
                    .body(Cow::Borrowed(body))
                    .unwrap(),
                None => Response::builder().status(404).body(Cow::Borrowed(&b""[..])).unwrap(),
            }
        })
        .with_url("http://lm.localhost/index.html")
        .with_background_color(if dark { (14, 16, 19, 255) } else { (243, 244, 246, 255) })
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |req: Request<String>| {
            let _ = ipc_proxy.send_event(UserEvent::Ipc(req.into_body()));
        })
        .build(&window)
        .expect("webview");

    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            Event::UserEvent(UserEvent::Js(js)) => {
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(UserEvent::Show) => {
                window.set_visible(true);
                window.set_focus();
            }
            Event::UserEvent(UserEvent::Ipc(body)) => {
                let Ok(msg) = serde_json::from_str::<Value>(&body) else { return };
                let id = msg["id"].as_u64().unwrap_or(0);
                let cmd = msg["cmd"].as_str().unwrap_or("").to_string();
                let args = msg["args"].clone();
                let reply = |ok: bool, data: Value| {
                    let _ = proxy.send_event(UserEvent::Js(format!("window.lm&&lm.reply({id},{ok},{data})")));
                };
                match cmd.as_str() {
                    "ready" => {
                        let _ = proxy.send_event(UserEvent::Show);
                        reply(true, json!(null));
                    }
                    "init" => reply(true, json!({ "config": cfg, "version": env!("CARGO_PKG_VERSION"), "mode": crate::setup::mode() })),
                    "chrome" => {
                        let dark = args["dark"].as_bool().unwrap_or(true);
                        let bg = u32::from_str_radix(args["bg"].as_str().unwrap_or("#0e1013").trim_start_matches('#'), 16).unwrap_or(0);
                        win::set_caption(hwnd, dark, bg);
                        reply(true, json!(null));
                    }
                    "set_config" => match serde_json::from_value::<Config>(args.clone()) {
                        Ok(next) => {
                            apply_config(&cfg, &next);
                            cfg = next;
                            let _ = config::save(&cfg);
                            reply(true, json!(cfg));
                        }
                        Err(e) => reply(false, json!(e.to_string())),
                    },
                    // One GET_REPORT on the headset dongle; no dongle means no I/O at all.
                    "headset" => reply(true, json!(crate::headset::read())),
                    "running_apps" => {
                        let apps: Vec<Value> = win::running_apps().into_iter().map(|(exe, title)| json!({ "exe": exe, "title": title })).collect();
                        reply(true, json!(apps));
                    }
                    "open_url" => {
                        win::open_url(args["url"].as_str().unwrap_or(""));
                        reply(true, json!(null));
                    }
                    _ => {
                        let _ = work_tx.send(Work::Cmd { id, cmd, args });
                    }
                }
            }
            _ => {}
        }
    });
}

fn apply_config(old: &Config, new: &Config) {
    if old.autostart != new.autostart {
        win::set_autostart(new.autostart && new.tray);
    }
    if old.tray != new.tray {
        if new.tray {
            if win::find_tray().is_null() {
                win::spawn_self(Some("--tray"));
            }
        } else {
            win::post_tray(windows_sys::Win32::UI::WindowsAndMessaging::WM_CLOSE, 0);
            win::set_autostart(false);
        }
    }
    win::post_tray(win::WM_LM_RELOAD, 0);
}

fn load_icon() -> Option<Icon> {
    // Resource id 1 is embedded by build.rs.
    tao::platform::windows::IconExtWindows::from_resource(1, None).ok()
}

fn send(proxy: &EventLoopProxy<UserEvent>, js: String) {
    let _ = proxy.send_event(UserEvent::Js(js));
}

fn event(proxy: &EventLoopProxy<UserEvent>, name: &str, data: Value) {
    send(proxy, format!("window.lm&&lm.event({},{})", json!(name), data));
}

fn is_link_error(e: &Error) -> bool {
    matches!(e, Error::Timeout | Error::Hid(_) | Error::NotFound)
}

/// Owns the mouse connection. Commands are processed one at a time, so HID++
/// replies never interleave; notifications arrive on the same queue.
fn worker(rx: Receiver<Work>, notify_tx: Sender<Work>, proxy: EventLoopProxy<UserEvent>) {
    let mut mouse: Option<Device> = None;
    let (raw_tx, raw_rx) = mpsc::channel::<Vec<u8>>();
    // Forward raw HID notifications into the work queue.
    std::thread::spawn(move || {
        while let Ok(r) = raw_rx.recv() {
            if notify_tx.send(Work::Notify(r)).is_err() {
                return;
            }
        }
    });
    let mut connected_sent: Option<bool> = None;
    let mut unsupported_sent: Option<String> = None;
    let mut next_try = Instant::now();
    loop {
        if mouse.is_none() && Instant::now() >= next_try {
            match Device::open(SW_ID, Some(raw_tx.clone())) {
                Ok(mut m) => {
                    let _ = m.ensure_onboard();
                    mouse = Some(m);
                }
                Err(e) => {
                    next_try = Instant::now() + Duration::from_secs(3);
                    let detail = if let Error::Protocol(p) = &e { Some(p.clone()) } else { None };
                    // Sent only when it changes, not on every retry.
                    if detail != unsupported_sent {
                        event(&proxy, "unsupported", json!(detail));
                        unsupported_sent = detail;
                    }
                }
            }
            let now = mouse.is_some();
            if connected_sent != Some(now) {
                connected_sent = Some(now);
                event(&proxy, "connection", json!(now));
            }
        }
        let wait = if mouse.is_none() { next_try.saturating_duration_since(Instant::now()).max(Duration::from_millis(50)) } else { Duration::from_secs(3600) };
        let msg = match rx.recv_timeout(wait) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        match msg {
            Work::Notify(r) => {
                let Some(m) = mouse.as_mut().and_then(|d| d.logi()) else { continue };
                if r.len() < 7 {
                    continue;
                }
                // HID++ 1.0 0x41: device (dis)connected on the receiver.
                if r[0] == 0x10 && r[2] == 0x41 {
                    let lost = r[4] & 0x40 != 0;
                    event(&proxy, "link", json!(!lost));
                    continue;
                }
                let onboard = m.t.feature(f::ONBOARD_PROFILES).unwrap_or(0);
                let battery = m.t.feature(f::UNIFIED_BATTERY).unwrap_or(0);
                // Event 0 of 0x8100 is "profile changed"; other events (DPI) must not be read as one.
                if r[2] == onboard && onboard != 0 && event_number(&r) == 0 {
                    let current = u16::from_be_bytes([r[4], r[5]]);
                    event(&proxy, "profile", json!(current));
                    win::post_tray(win::WM_LM_PROFILE, current as usize);
                } else if r[2] == battery && battery != 0 && event_number(&r) == 0 {
                    event(&proxy, "battery", json!({ "level": r[4].min(100), "charging": matches!(r[6], 1..=3) }));
                }
            }
            Work::Cmd { id, cmd, args } => {
                let reply = |ok: bool, data: Value| send(&proxy, format!("window.lm&&lm.reply({id},{ok},{data})"));
                let Some(m) = mouse.as_mut() else {
                    reply(false, json!("disconnected"));
                    continue;
                };
                let result = run_cmd(m, &cmd, &args);
                match result {
                    Ok(v) => reply(true, v),
                    Err(e) => {
                        let link = is_link_error(&e);
                        reply(false, json!(e.to_string()));
                        if link {
                            mouse = None;
                            next_try = Instant::now();
                        }
                    }
                }
            }
        }
    }
}

fn run_cmd(m: &mut Device, cmd: &str, args: &Value) -> hidpp::Result<Value> {
    let sector = |a: &Value| a["sector"].as_u64().unwrap_or(0) as u16;
    Ok(match cmd {
        "status" => json!(m.status()?),
        "profiles" => json!(m.profiles()?),
        "save_profile" => {
            let p: Profile = serde_json::from_value(args["profile"].clone()).map_err(|e| Error::Protocol(e.to_string()))?;
            // Returns the stored state, including any macro sectors that were assigned.
            json!(m.save_profile(p)?)
        }
        "set_current" => {
            let s = sector(args);
            m.set_current(s)?;
            win::post_tray(win::WM_LM_PROFILE, s as usize);
            json!(s)
        }
        "set_enabled" => {
            m.set_enabled(sector(args), args["enabled"].as_bool().unwrap_or(true))?;
            json!(m.profiles()?)
        }
        "reset_profile" => {
            m.reset_profile(sector(args))?;
            json!(m.profiles()?)
        }
        "preview_dpi" => {
            m.preview_dpi(args["dpi"].as_u64().unwrap_or(800) as u16)?;
            json!(null)
        }
        _ => return Err(Error::Protocol(format!("unknown command {cmd}"))),
    })
}
