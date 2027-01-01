use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager};

use crate::typing;
use crate::window_mgr;

#[derive(Default)]
struct TypingRuntime {
    prefix: String,
    suggestions: Vec<String>,
    last_hwnd: isize,
    last_proc: Option<String>,
    last_proc_check: Option<std::time::Instant>,
}

static SUGGESTIONS_VISIBLE: AtomicBool = AtomicBool::new(false);
static LAST_TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
static RUNTIME: OnceLock<Mutex<TypingRuntime>> = OnceLock::new();
static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
static EVENT_TX: OnceLock<mpsc::Sender<HookEvent>> = OnceLock::new();

#[derive(Debug, Clone)]
enum HookEvent {
    Key {
        vk: u32,
        scan: u32,
        ctrl: bool,
        alt: bool,
        shift: bool,
        win: bool,
    },
    AcceptActive,
}

fn runtime() -> &'static Mutex<TypingRuntime> {
    RUNTIME.get_or_init(|| Mutex::new(TypingRuntime::default()))
}

pub fn hide_suggestions(app: &AppHandle) {
    SUGGESTIONS_VISIBLE.store(false, Ordering::SeqCst);
    if let Ok(mut rt) = runtime().lock() {
        rt.prefix.clear();
        rt.suggestions.clear();
    }
    window_mgr::hide_window(app, window_mgr::WIN_SUGGESTION_BAR);
}

pub fn accept_suggestion(app: &AppHandle, chosen_text: Option<&str>) {
    let (prefix_len, text_to_insert, target_hwnd) = {
        let Ok(mut rt) = runtime().lock() else {
            return;
        };
        let selected = match chosen_text {
            Some(t) if !t.trim().is_empty() => t.trim().to_string(),
            _ => match rt.suggestions.first() {
                Some(t) => t.clone(),
                None => return,
            },
        };
        let plen = rt.prefix.chars().count();
        let hwnd = LAST_TARGET_HWND.load(Ordering::SeqCst);
        rt.prefix.clear();
        rt.suggestions.clear();
        (plen, selected, hwnd)
    };

    SUGGESTIONS_VISIBLE.store(false, Ordering::SeqCst);
    window_mgr::hide_window(app, window_mgr::WIN_SUGGESTION_BAR);

    #[cfg(target_os = "windows")]
    std::thread::spawn(move || {
        send_completion_text(target_hwnd, prefix_len, &text_to_insert);
    });
    #[cfg(not(target_os = "windows"))]
    let _ = (prefix_len, text_to_insert, target_hwnd);
}

#[cfg(target_os = "windows")]
fn send_completion_text(target_hwnd: isize, backspaces: usize, text: &str) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_BACK,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

    unsafe {
        if target_hwnd != 0 {
            let fg = GetForegroundWindow();
            if fg.0 as isize != target_hwnd {
                let _ = SetForegroundWindow(HWND(target_hwnd as *mut _));
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(12));

        let mut inputs: Vec<INPUT> = Vec::with_capacity(backspaces * 2 + text.len() * 2);

        for _ in 0..backspaces {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_BACK,
                        wScan: 0,
                        dwFlags: Default::default(),
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_BACK,
                        wScan: 0,
                        dwFlags: KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
        }

        for unit in text.encode_utf16() {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            });
        }

        if !inputs.is_empty() {
            let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

#[cfg(target_os = "windows")]
mod win_hook {
    use super::*;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetKeyboardLayout, GetKeyboardState, ToUnicodeEx, VK_BACK, VK_CONTROL,
        VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_LWIN, VK_MENU, VK_NEXT,
        VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetGUIThreadInfo, GetForegroundWindow, GetMessageW,
        GetWindowThreadProcessId, PeekMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
        GUITHREADINFO, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE, WH_KEYBOARD_LL, WM_KEYDOWN,
        WM_SYSKEYDOWN,
    };

    const LLKHF_INJECTED_FLAG: u32 = 0x10;

    fn key_down(vk: u16) -> bool {
        unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
    }

    unsafe extern "system" fn low_level_keyboard_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code >= 0 && (wparam.0 as u32 == WM_KEYDOWN || wparam.0 as u32 == WM_SYSKEYDOWN) {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            // Ignore synthetic SendInput events so we never loop on our own completions
            if (kb.flags.0 & LLKHF_INJECTED_FLAG) == 0 {
                let ctrl = key_down(VK_CONTROL.0);
                let alt = key_down(VK_MENU.0);
                let shift = key_down(VK_SHIFT.0);
                let win = key_down(VK_LWIN.0) || key_down(VK_RWIN.0);

                // Fast Tab completion when suggestion bar is visible
                if kb.vkCode == VK_TAB.0 as u32
                    && !ctrl
                    && !alt
                    && !shift
                    && !win
                    && SUGGESTIONS_VISIBLE.load(Ordering::Relaxed)
                {
                    if let Some(tx) = EVENT_TX.get() {
                        let _ = tx.send(HookEvent::AcceptActive);
                    }
                    return LRESULT(1);
                }

                if let Some(tx) = EVENT_TX.get() {
                    let _ = tx.send(HookEvent::Key {
                        vk: kb.vkCode,
                        scan: kb.scanCode,
                        ctrl,
                        alt,
                        shift,
                        win,
                    });
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    fn get_caret_screen_pos(fg_hwnd: HWND) -> (i32, i32) {
        unsafe {
            let mut pid = 0u32;
            let tid = GetWindowThreadProcessId(fg_hwnd, Some(&mut pid));
            let mut gui = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(tid, &mut gui).is_ok()
                && !gui.hwndCaret.0.is_null()
                && (gui.rcCaret.right > gui.rcCaret.left || gui.rcCaret.bottom > gui.rcCaret.top)
            {
                let mut pt = POINT {
                    x: gui.rcCaret.left,
                    y: gui.rcCaret.bottom + 4,
                };
                if ClientToScreen(gui.hwndCaret, &mut pt).as_bool() {
                    return (pt.x, pt.y);
                }
            }
        }
        let cursor = window_mgr::get_cursor_position();
        (cursor.x, cursor.y + 24)
    }

    fn translate_vk_to_char(vk: u32, scan: u32, shift: bool, fg_hwnd: HWND) -> Option<char> {
        unsafe {
            let mut pid = 0u32;
            let tid = GetWindowThreadProcessId(fg_hwnd, Some(&mut pid));
            let hkl = GetKeyboardLayout(tid);
            let mut state = [0u8; 256];
            let _ = GetKeyboardState(&mut state);
            if shift {
                state[VK_SHIFT.0 as usize] = 0x80;
            }
            let mut buf = [0u16; 8];
            let ret = ToUnicodeEx(vk, scan, &state, &mut buf, 0, Some(hkl));
            if ret == 1 {
                char::from_u32(buf[0] as u32)
            } else {
                None
            }
        }
    }

    fn worker_loop(rx: mpsc::Receiver<HookEvent>) {
        while let Ok(ev) = rx.recv() {
            let Some(app) = APP_HANDLE.get() else {
                continue;
            };
            let typing_enabled = app
                .try_state::<crate::tray::TrayRuntimeState>()
                .map(|t| t.is_typing_enabled())
                .unwrap_or(false);

            if !typing_enabled {
                if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                    hide_suggestions(app);
                }
                continue;
            }

            match ev {
                HookEvent::AcceptActive => {
                    accept_suggestion(app, None);
                    continue;
                }
                HookEvent::Key {
                    vk,
                    scan,
                    ctrl,
                    alt,
                    shift,
                    win,
                } => {
                    // Navigation, modifiers, or Escape/Enter/Space reset buffer
                    if ctrl || alt || win {
                        if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                            hide_suggestions(app);
                        } else if let Ok(mut rt) = runtime().lock() {
                            rt.prefix.clear();
                        }
                        continue;
                    }

                    let reset_key = matches!(
                        vk as u16,
                        x if x == VK_SPACE.0
                            || x == VK_RETURN.0
                            || x == VK_ESCAPE.0
                            || x == VK_LEFT.0
                            || x == VK_RIGHT.0
                            || x == VK_UP.0
                            || x == VK_DOWN.0
                            || x == VK_HOME.0
                            || x == VK_END.0
                            || x == VK_PRIOR.0
                            || x == VK_NEXT.0
                            || x == VK_DELETE.0
                    );
                    if reset_key {
                        if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                            hide_suggestions(app);
                        } else if let Ok(mut rt) = runtime().lock() {
                            rt.prefix.clear();
                        }
                        continue;
                    }

                    let fg_hwnd = unsafe { GetForegroundWindow() };
                    if fg_hwnd.0.is_null() {
                        continue;
                    }
                    let fg_val = fg_hwnd.0 as isize;
                    LAST_TARGET_HWND.store(fg_val, Ordering::SeqCst);

                    // Check foreground process name (cached for 350ms to stay ultra-light)
                    let proc_name = {
                        let Ok(mut rt) = runtime().lock() else {
                            continue;
                        };
                        if rt.last_hwnd != fg_val {
                            rt.prefix.clear();
                            rt.suggestions.clear();
                            rt.last_hwnd = fg_val;
                            rt.last_proc_check = None;
                            SUGGESTIONS_VISIBLE.store(false, Ordering::SeqCst);
                            window_mgr::hide_window(app, window_mgr::WIN_SUGGESTION_BAR);
                        }
                        let stale = rt
                            .last_proc_check
                            .map(|t| t.elapsed() > std::time::Duration::from_millis(350))
                            .unwrap_or(true);
                        if stale {
                            rt.last_proc = typing::get_foreground_process_name();
                            rt.last_proc_check = Some(std::time::Instant::now());
                        }
                        rt.last_proc.clone()
                    };

                    if vk == VK_BACK.0 as u32 {
                        let prefix_now = {
                            let Ok(mut rt) = runtime().lock() else {
                                continue;
                            };
                            rt.prefix.pop();
                            rt.prefix.clone()
                        };
                        update_suggestions_ui(app, fg_hwnd, &prefix_now, proc_name.as_deref());
                        continue;
                    }

                    let Some(ch) = translate_vk_to_char(vk, scan, shift, fg_hwnd) else {
                        continue;
                    };
                    if ch.is_alphabetic() || ch == '_' || (ch >= '\u{0600}' && ch <= '\u{06FF}') {
                        let prefix_now = {
                            let Ok(mut rt) = runtime().lock() else {
                                continue;
                            };
                            if rt.prefix.chars().count() < 40 {
                                rt.prefix.push(ch);
                            }
                            rt.prefix.clone()
                        };
                        update_suggestions_ui(app, fg_hwnd, &prefix_now, proc_name.as_deref());
                    } else if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                        hide_suggestions(app);
                    } else if let Ok(mut rt) = runtime().lock() {
                        rt.prefix.clear();
                    }
                }
            }
        }
    }

    fn update_suggestions_ui(
        app: &AppHandle,
        fg_hwnd: HWND,
        prefix: &str,
        proc_name: Option<&str>,
    ) {
        if prefix.chars().count() < 2 {
            if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                hide_suggestions(app);
            }
            return;
        }
        let Some(state) = app.try_state::<crate::AppState>() else {
            return;
        };
        let res = typing::suggest_completions(&state.db, prefix, proc_name);
        if res.rule_mode == "block" || res.suggestions.is_empty() {
            hide_suggestions(app);
            return;
        }

        if let Ok(mut rt) = runtime().lock() {
            rt.suggestions = res.suggestions.clone();
        }
        SUGGESTIONS_VISIBLE.store(true, Ordering::SeqCst);

        let (x, y) = get_caret_screen_pos(fg_hwnd);
        window_mgr::show_suggestion_bar(app, Some(x), Some(y));

        let payload = serde_json::json!({
            "input": prefix,
            "suggestions": res.suggestions,
            "segmented": res.segmented.is_some(),
            "code_detected": res.code_detected,
        });
        let json_str = payload.to_string();
        let app_eval = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(win) = app_eval.get_webview_window(window_mgr::WIN_SUGGESTION_BAR) {
                let _ = win.eval(&format!(
                    "window.__hintSuggestions && window.__hintSuggestions({json_str});"
                ));
            }
        });
        let _ = app.emit("hint://typing-suggestions", payload);
    }

    pub fn spawn_worker(app: AppHandle) {
        if APP_HANDLE.set(app).is_err() {
            return;
        }
        let (tx, rx) = mpsc::channel::<HookEvent>();
        let _ = EVENT_TX.set(tx);

        let _ = std::thread::Builder::new()
            .name("hint-typing-worker".into())
            .spawn(move || {
                worker_loop(rx);
            });

        let _ = std::thread::Builder::new()
            .name("hint-typing-hook".into())
            .spawn(move || unsafe {
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), None, 0).ok();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
                if let Some(h) = hook {
                    let _ = UnhookWindowsHookEx(h);
                }
            });
    }
}

#[cfg(not(target_os = "windows"))]
mod win_hook {
    use super::*;
    pub fn spawn_worker(_app: AppHandle) {}
}

pub use win_hook::spawn_worker;
