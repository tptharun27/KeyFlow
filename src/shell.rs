use crate::engine::{self, Shared};
use std::{ptr::null_mut, sync::OnceLock};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::windows::WindowExtWindows,
    window::{Theme, WindowBuilder},
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
use wry::{WebContext, WebViewBuilder};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn report(s: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(s).as_ptr(),
            wide("KeyFlow").as_ptr(),
            MB_ICONERROR,
        );
    }
}
static EVENTS: OnceLock<EventLoopProxy<String>> = OnceLock::new();
pub(crate) fn emit(msg: &str) {
    if let Some(p) = EVENTS.get() {
        let _ = p.send_event(msg.to_owned());
    }
}
const TRAY: u32 = WM_APP + 43;
fn notify(hwnd: HWND, action: u32, text: &str) -> bool {
    unsafe {
        let mut n: NOTIFYICONDATAW = std::mem::zeroed();
        n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        n.hWnd = hwnd;
        n.uID = 1;
        n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        n.uCallbackMessage = TRAY;
        n.hIcon = LoadIconW(GetModuleHandleW(null_mut()), 1usize as _);
        for (c, x) in n.szTip.iter_mut().zip(text.encode_utf16()) {
            *c = x
        }
        Shell_NotifyIconW(action, &n) != 0
    }
}
unsafe extern "system" fn callback(
    hwnd: HWND,
    msg: u32,
    w: usize,
    l: isize,
    _id: usize,
    restart: usize,
) -> isize {
    unsafe {
        if msg == TRAY {
            match l as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => emit("show"),
                WM_RBUTTONUP => {
                    let menu = CreatePopupMenu();
                    let actions = [
                        ("Open KeyFlow", "show"),
                        ("Pause / Resume     F9", "pause"),
                        ("Stop typing            F8", "stop"),
                        ("Quit KeyFlow", "quit"),
                    ];
                    for (i, (label, _)) in actions.iter().enumerate() {
                        AppendMenuW(menu, MF_STRING, i + 1, wide(label).as_ptr());
                    }
                    let mut pt = POINT::default();
                    GetCursorPos(&mut pt);
                    SetForegroundWindow(hwnd);
                    let item = TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_RIGHTBUTTON,
                        pt.x,
                        pt.y,
                        0,
                        hwnd,
                        null_mut(),
                    );
                    DestroyMenu(menu);
                    if item > 0 {
                        emit(actions[item as usize - 1].1)
                    }
                }
                _ => (),
            }
            return 0;
        }
        if msg == WM_HOTKEY && matches!(w, 8 | 9) {
            emit(if w == 8 { "stop" } else { "pause" });
            return 0;
        }
        if msg == WM_TIMER && w == 905 {
            emit("tick");
            return 0;
        }
        if msg as usize == restart && restart != 0 {
            emit("recreate")
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

pub fn open(shared: Shared) {
    let (url, admin) = {
        let s = shared.lock().unwrap();
        (format!("{}/", s.local_url()), s.auth.admin.clone())
    };
    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let _ = EVENTS.set(event_loop.create_proxy());
    let profile =
        std::env::var_os("LOCALAPPDATA").map(|base| std::path::PathBuf::from(base).join("KeyFlow"));
    let light = profile
        .as_ref()
        .and_then(|dir| std::fs::read_to_string(dir.join("theme.txt")).ok())
        .is_some_and(|value| value.trim() == "light");
    let window = WindowBuilder::new()
        .with_title("KeyFlow")
        .with_theme(Some(if light { Theme::Light } else { Theme::Dark }))
        .with_inner_size(LogicalSize::new(1060., 740.))
        .with_min_inner_size(LogicalSize::new(720., 520.))
        .build(&event_loop)
        .unwrap();
    let hwnd = window.hwnd() as HWND;
    let mut tray = unsafe {
        let icon = LoadIconW(GetModuleHandleW(null_mut()), 1usize as _);
        SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon as isize);
        SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, icon as isize);
        let restart = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        SetTimer(hwnd, 905, 125, None);
        SetWindowSubclass(hwnd, Some(callback), 15, restart as usize) != 0
            && notify(hwnd, NIM_ADD, "KeyFlow • Ready")
    };
    let path = profile.as_ref().map(|dir| dir.join("WebView"));
    let mut ctx = WebContext::new(path);
    let allowed = url.clone();
    let ipc_origin = url.clone();
    let view = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_url(&url)
        .with_incognito(true)
        .with_devtools(false)
        .with_download_started_handler(|_, _| false)
        .with_initialization_script_for_main_only(
            format!("if(location.href==='{url}'){{window.desktopToken='{admin}';window.lightTheme={light};}}"),
            true,
        )
        .with_navigation_handler(move |dest| dest == allowed)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |r| {
            if r.uri().to_string() == ipc_origin
                && matches!(
                    r.body().as_str(),
                    "hide" | "quit" | "browser" | "tray-on" | "tray-off" | "top-on" | "top-off" | "light" | "dark"
                )
            {
                emit(r.body())
            }
        })
        .build(&window);
    let _webview = match view {
        Ok(w) => w,
        Err(_) => {
            notify(hwnd, NIM_DELETE, "");
            report("Could not open the dashboard. Check Microsoft Edge WebView2.");
            return;
        }
    };
    let mut minimize = true;
    let mut active = false;
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let _keep_alive = &_webview;
        let action = match event {
            Event::UserEvent(a) => a,
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if minimize && tray {
                    "hide".to_string()
                } else {
                    "quit".to_string()
                }
            }
            _ => return,
        };
        match action.as_str() {
            "light" | "dark" => {
                window.set_theme(Some(if action == "light" {
                    Theme::Light
                } else {
                    Theme::Dark
                }));
                if let Some(dir) = &profile {
                    if std::fs::create_dir_all(dir)
                        .and_then(|_| std::fs::write(dir.join("theme.txt"), &action))
                        .is_err()
                    {
                        shared
                            .lock()
                            .unwrap()
                            .log("Could not save the selected theme.");
                    }
                }
            }
            "paired" => window.set_minimized(true),
            "show" => {
                window.set_visible(true);
                window.set_minimized(false);
                window.set_focus();
            }
            "hide" => {
                if tray {
                    window.set_visible(false)
                } else {
                    window.set_minimized(true)
                }
            }
            "recreate" => {
                tray = notify(hwnd, NIM_ADD, "KeyFlow");
                if !tray {
                    window.set_visible(true)
                }
            }
            "pause" => engine::pause(&mut shared.lock().unwrap()),
            "stop" => engine::stop(&mut shared.lock().unwrap(), "Typing stopped"),
            "tray-off" => minimize = false,
            "tray-on" => minimize = true,
            "top-on" => window.set_always_on_top(true),
            "top-off" => window.set_always_on_top(false),
            "browser" => unsafe {
                ShellExecuteW(
                    hwnd,
                    wide("open").as_ptr(),
                    wide(&url).as_ptr(),
                    null_mut(),
                    null_mut(),
                    SW_SHOWNORMAL,
                );
            },
            "tick" => {
                let mut s = shared.lock().unwrap();
                if s.job.busy() != active {
                    active = s.job.busy();
                    unsafe {
                        if active {
                            for k in [8, 9] {
                                if RegisterHotKey(
                                    hwnd,
                                    k,
                                    MOD_NOREPEAT,
                                    if k == 8 { VK_F8 } else { VK_F9 } as u32,
                                ) == 0
                                {
                                    s.log(&format!("F{k} unavailable. Use the on-screen controls."))
                                }
                            }
                        } else {
                            UnregisterHotKey(hwnd, 8);
                            UnregisterHotKey(hwnd, 9);
                        }
                    }
                    notify(
                        hwnd,
                        NIM_MODIFY,
                        if active {
                            "KeyFlow • Job active • F8 stops"
                        } else {
                            "KeyFlow • Ready"
                        },
                    );
                }
            }
            "quit" => {
                engine::stop(&mut shared.lock().unwrap(), "Closing KeyFlow");
                unsafe {
                    KillTimer(hwnd, 905);
                    UnregisterHotKey(hwnd, 8);
                    UnregisterHotKey(hwnd, 9);
                    RemoveWindowSubclass(hwnd, Some(callback), 15);
                }
                notify(hwnd, NIM_DELETE, "");
                *flow = ControlFlow::Exit
            }
            _ => (),
        }
    })
}
