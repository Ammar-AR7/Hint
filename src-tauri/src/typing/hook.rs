use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

use crate::typing;
use crate::window_mgr;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypingDiagnostics {
    pub hook_installed: bool,
    pub events_received: u64,
    pub last_key_ms: Option<u64>,
    pub last_proc: Option<String>,
    pub last_prefix: String,
    #[serde(default)]
    pub last_prefix_len: usize,
    #[serde(default)]
    pub last_accepted_prefix_len: usize,
    pub last_suggestion_count: usize,
    pub last_rule_mode: String,
}

#[derive(Default)]
struct DiagnosticsMeta {
    last_proc: Option<String>,
    last_prefix: String,
    last_prefix_len: usize,
    last_accepted_prefix_len: usize,
    last_suggestion_count: usize,
    last_rule_mode: String,
}

#[derive(Default)]
struct TypingRuntime {
    prefix: String,
    suggestions: Vec<String>,
    selected_index: usize,
    last_segmented: bool,
    last_code_detected: bool,
    last_hwnd: isize,
    last_proc: Option<String>,
    last_proc_check: Option<std::time::Instant>,
    last_activity: Option<std::time::Instant>,
}

static SUGGESTIONS_VISIBLE: AtomicBool = AtomicBool::new(false);
static HAS_PREFIX: AtomicBool = AtomicBool::new(false);
static SUGGESTIONS_GEN: AtomicU64 = AtomicU64::new(0);
static SUGGESTION_BAR_HWND: AtomicIsize = AtomicIsize::new(0);
static LAST_TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
static HOOK_INSTALLED: AtomicBool = AtomicBool::new(false);
static EVENTS_RECEIVED: AtomicU64 = AtomicU64::new(0);
static LAST_KEY_MS: AtomicU64 = AtomicU64::new(0);
static DIAG_META: OnceLock<Mutex<DiagnosticsMeta>> = OnceLock::new();
static RUNTIME: OnceLock<Mutex<TypingRuntime>> = OnceLock::new();
static APP_HANDLE: OnceLock<AppHandle> = OnceLock::new();
static EVENT_TX: OnceLock<mpsc::Sender<HookEvent>> = OnceLock::new();

#[cfg(target_os = "windows")]
const HINT_SYNTHETIC_EXTRA_INFO: usize = 0x4849_4E54; // "HINT"

#[derive(Debug, Clone)]
enum HookEvent {
    Key {
        vk: u32,
        scan: u32,
        ctrl: bool,
        alt: bool,
        shift: bool,
        lshift: bool,
        rshift: bool,
        caps: bool,
        win: bool,
    },
    MouseClick {
        x: i32,
        y: i32,
    },
    MoveSelection(i32),
    AcceptIndex(usize),
    AcceptActive,
}

fn runtime() -> &'static Mutex<TypingRuntime> {
    RUNTIME.get_or_init(|| Mutex::new(TypingRuntime::default()))
}

fn diag_meta() -> &'static Mutex<DiagnosticsMeta> {
    DIAG_META.get_or_init(|| Mutex::new(DiagnosticsMeta::default()))
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn record_diag_meta(
    proc_name: Option<String>,
    prefix: Option<&str>,
    accepted_prefix_len: Option<usize>,
    suggestion_count: Option<usize>,
    rule_mode: Option<&str>,
) {
    if let Ok(mut meta) = diag_meta().lock() {
        if let Some(p) = proc_name {
            meta.last_proc = Some(p);
        }
        if let Some(pref) = prefix {
            meta.last_prefix_len = pref.chars().count();
            meta.last_prefix = pref.to_string();
        }
        if let Some(aplen) = accepted_prefix_len {
            meta.last_accepted_prefix_len = aplen;
            meta.last_prefix_len = aplen;
        }
        if let Some(count) = suggestion_count {
            meta.last_suggestion_count = count;
        }
        if let Some(mode) = rule_mode {
            meta.last_rule_mode = mode.to_string();
        }
    }
}

pub fn diagnostics() -> TypingDiagnostics {
    let last_ms = LAST_KEY_MS.load(Ordering::Relaxed);
    let meta = diag_meta()
        .lock()
        .map(|m| {
            (
                m.last_proc.clone(),
                m.last_prefix.clone(),
                m.last_prefix_len,
                m.last_accepted_prefix_len,
                m.last_suggestion_count,
                m.last_rule_mode.clone(),
            )
        })
        .unwrap_or_default();
    TypingDiagnostics {
        hook_installed: HOOK_INSTALLED.load(Ordering::Relaxed),
        events_received: EVENTS_RECEIVED.load(Ordering::Relaxed),
        last_key_ms: if last_ms == 0 { None } else { Some(last_ms) },
        last_proc: meta.0,
        last_prefix: meta.1,
        last_prefix_len: meta.2,
        last_accepted_prefix_len: meta.3,
        last_suggestion_count: meta.4,
        last_rule_mode: meta.5,
    }
}

/// Lock-free hook entry point called from `WH_MOUSE_LL` on any mouse button down.
/// Ignored if nothing is buffered/visible; otherwise forwarded to the worker thread,
/// which skips clicks inside the suggestion bar rect so pill clicks still accept cleanly.
pub fn reset_on_click(click_x: i32, click_y: i32) {
    if !SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) && !HAS_PREFIX.load(Ordering::Relaxed) {
        return;
    }
    if let Some(tx) = EVENT_TX.get() {
        let _ = tx.send(HookEvent::MouseClick {
            x: click_x,
            y: click_y,
        });
    }
}

fn hide_bar_window_guarded(app: &AppHandle, hide_gen: u64) {
    let app_c = app.clone();
    let _ = app.run_on_main_thread(move || {
        if SUGGESTIONS_GEN.load(Ordering::SeqCst) != hide_gen
            || SUGGESTIONS_VISIBLE.load(Ordering::SeqCst)
        {
            return;
        }
        if let Some(win) = app_c.get_webview_window(window_mgr::WIN_SUGGESTION_BAR) {
            #[cfg(target_os = "windows")]
            if let Ok(raw_hwnd) = win.hwnd() {
                SUGGESTION_BAR_HWND.store(raw_hwnd.0 as isize, Ordering::SeqCst);
            }
            let _ = win.eval(
                "window.__hintSuggestions && window.__hintSuggestions({\"input\":\"\",\"suggestions\":[]});",
            );
            let _ = win.hide();
        }
    });
}

pub fn hide_suggestions(app: &AppHandle) {
    let hide_gen = SUGGESTIONS_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    SUGGESTIONS_VISIBLE.store(false, Ordering::SeqCst);
    HAS_PREFIX.store(false, Ordering::SeqCst);
    if let Ok(mut rt) = runtime().lock() {
        rt.prefix.clear();
        rt.suggestions.clear();
        rt.selected_index = 0;
        rt.last_activity = None;
    }
    hide_bar_window_guarded(app, hide_gen);
}

pub fn accept_suggestion(app: &AppHandle, chosen_text: Option<&str>) {
    let (prefix_len, text_to_insert, target_hwnd) = {
        let Ok(mut rt) = runtime().lock() else {
            return;
        };
        let selected = match chosen_text {
            Some(t) if !t.trim().is_empty() => t.trim().to_string(),
            _ => match rt
                .suggestions
                .get(rt.selected_index)
                .or_else(|| rt.suggestions.first())
            {
                Some(t) => t.clone(),
                None => return,
            },
        };
        let plen = rt.prefix.chars().count();
        let hwnd = LAST_TARGET_HWND.load(Ordering::SeqCst);
        rt.prefix.clear();
        rt.suggestions.clear();
        rt.selected_index = 0;
        rt.last_activity = None;
        (plen, selected, hwnd)
    };

    let hide_gen = SUGGESTIONS_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    SUGGESTIONS_VISIBLE.store(false, Ordering::SeqCst);
    HAS_PREFIX.store(false, Ordering::SeqCst);
    record_diag_meta(None, None, Some(prefix_len), Some(0), None);
    hide_bar_window_guarded(app, hide_gen);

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
        let sb_hwnd = SUGGESTION_BAR_HWND.load(Ordering::Relaxed);
        if target_hwnd != 0 && target_hwnd != sb_hwnd {
            let fg = GetForegroundWindow();
            if fg.0 as isize != target_hwnd {
                let _ = SetForegroundWindow(HWND(target_hwnd as *mut _));
                std::thread::sleep(std::time::Duration::from_millis(35));
            } else {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        } else {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        // Send backspaces as a separate batch first so Chrome/Electron/Notepad/Word
        // never drop or reorder them against the Unicode insertion batch.
        if backspaces > 0 {
            let mut bs_inputs: Vec<INPUT> = Vec::with_capacity(backspaces * 2);
            for _ in 0..backspaces {
                bs_inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_BACK,
                            wScan: 0,
                            dwFlags: Default::default(),
                            time: 0,
                            dwExtraInfo: HINT_SYNTHETIC_EXTRA_INFO,
                        },
                    },
                });
                bs_inputs.push(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_BACK,
                            wScan: 0,
                            dwFlags: KEYEVENTF_KEYUP,
                            time: 0,
                            dwExtraInfo: HINT_SYNTHETIC_EXTRA_INFO,
                        },
                    },
                });
            }
            let _ = SendInput(&bs_inputs, std::mem::size_of::<INPUT>() as i32);
            std::thread::sleep(std::time::Duration::from_millis(15));
        }

        let mut txt_inputs: Vec<INPUT> = Vec::with_capacity(text.len() * 2);
        for unit in text.encode_utf16() {
            txt_inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE,
                        time: 0,
                        dwExtraInfo: HINT_SYNTHETIC_EXTRA_INFO,
                    },
                },
            });
            txt_inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(0),
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: HINT_SYNTHETIC_EXTRA_INFO,
                    },
                },
            });
        }

        if !txt_inputs.is_empty() {
            let _ = SendInput(&txt_inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

#[cfg(target_os = "windows")]
mod win_hook {
    use super::*;
    use tauri::PhysicalPosition;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetKeyState, GetKeyboardLayout, ToUnicodeEx, VK_BACK, VK_CAPITAL,
        VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_LMENU, VK_LSHIFT,
        VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN,
        VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetSystemMetrics,
        GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, PeekMessageW,
        SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW, ShowWindow, UnhookWindowsHookEx,
        GUITHREADINFO, GWL_EXSTYLE, HWND_TOPMOST, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE,
        SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
        SW_SHOWNOACTIVATE, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW,
    };

    const LLKHF_INJECTED_FLAG: u32 = 0x10;
    const TOUNICODE_NO_STATE_CHANGE: u32 = 0x04;
    const IDLE_AUTO_HIDE: std::time::Duration = std::time::Duration::from_secs(4);
    const POLL_TICK: std::time::Duration = std::time::Duration::from_millis(500);

    fn is_point_in_suggestion_bar(x: i32, y: i32) -> bool {
        let sb_hwnd = SUGGESTION_BAR_HWND.load(Ordering::Relaxed);
        if sb_hwnd == 0 {
            return false;
        }
        unsafe {
            let mut rect = RECT::default();
            if GetWindowRect(HWND(sb_hwnd as *mut _), &mut rect).is_ok() {
                return x >= rect.left - 2
                    && x <= rect.right + 2
                    && y >= rect.top - 2
                    && y <= rect.bottom + 2;
            }
        }
        false
    }

    fn clamp_to_virtual_screen(x: i32, y: i32, width: i32, height: i32) -> (i32, i32) {
        unsafe {
            let vx = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let vy = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            let (left, top, sw, sh) = if vw > width + 16 && vh > height + 48 {
                (vx, vy, vw, vh)
            } else {
                (
                    0,
                    0,
                    GetSystemMetrics(SM_CXSCREEN).max(width + 16),
                    GetSystemMetrics(SM_CYSCREEN).max(height + 48),
                )
            };
            let cx = x.clamp(left + 8, (left + sw - width - 8).max(left + 8));
            let cy = y.clamp(top + 8, (top + sh - height - 48).max(top + 8));
            (cx, cy)
        }
    }

    fn clear_prefix_only() {
        HAS_PREFIX.store(false, Ordering::SeqCst);
        if let Ok(mut rt) = runtime().lock() {
            rt.prefix.clear();
            rt.last_activity = None;
        }
    }

    fn key_down(vk: u16) -> bool {
        unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
    }

    fn key_toggled(vk: u16) -> bool {
        unsafe { (GetKeyState(vk as i32) as u16 & 0x0001) != 0 }
    }

    fn is_word_char(ch: char) -> bool {
        ch.is_alphabetic() || ch == '_' || ('\u{0621}'..='\u{065F}').contains(&ch)
    }

    unsafe extern "system" fn low_level_keyboard_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code >= 0 && (wparam.0 as u32 == WM_KEYDOWN || wparam.0 as u32 == WM_SYSKEYDOWN) {
            let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
            // Ignore synthetic SendInput events so we never loop on our own completions
            if (kb.flags.0 & LLKHF_INJECTED_FLAG) == 0 && kb.dwExtraInfo != HINT_SYNTHETIC_EXTRA_INFO {
                EVENTS_RECEIVED.fetch_add(1, Ordering::Relaxed);
                LAST_KEY_MS.store(now_epoch_ms(), Ordering::Relaxed);

                let ctrl = key_down(VK_CONTROL.0);
                let alt = key_down(VK_MENU.0);
                let lshift = key_down(VK_LSHIFT.0);
                let rshift = key_down(VK_RSHIFT.0);
                let shift = lshift || rshift || key_down(VK_SHIFT.0);
                let caps = key_toggled(VK_CAPITAL.0);
                let win = key_down(VK_LWIN.0) || key_down(VK_RWIN.0);

                // When suggestions bar is visible, support keyboard navigation & quick accept:
                //   Alt+Right / Alt+Left -> cycle active suggestion
                //   Alt+1..5             -> accept specific suggestion index immediately
                //   Tab                  -> accept currently highlighted suggestion
                if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                    if alt && !ctrl && !win {
                        if kb.vkCode == VK_RIGHT.0 as u32 {
                            if let Some(tx) = EVENT_TX.get() {
                                let _ = tx.send(HookEvent::MoveSelection(1));
                            }
                            return LRESULT(1);
                        }
                        if kb.vkCode == VK_LEFT.0 as u32 {
                            if let Some(tx) = EVENT_TX.get() {
                                let _ = tx.send(HookEvent::MoveSelection(-1));
                            }
                            return LRESULT(1);
                        }
                        if (0x31..=0x35).contains(&kb.vkCode) {
                            let idx = (kb.vkCode - 0x31) as usize;
                            if let Some(tx) = EVENT_TX.get() {
                                let _ = tx.send(HookEvent::AcceptIndex(idx));
                            }
                            return LRESULT(1);
                        }
                    }

                    if kb.vkCode == VK_TAB.0 as u32 && !ctrl && !alt && !shift && !win {
                        if let Some(tx) = EVENT_TX.get() {
                            let _ = tx.send(HookEvent::AcceptActive);
                        }
                        return LRESULT(1);
                    }
                }

                if let Some(tx) = EVENT_TX.get() {
                    let _ = tx.send(HookEvent::Key {
                        vk: kb.vkCode,
                        scan: kb.scanCode,
                        ctrl,
                        alt,
                        shift,
                        lshift,
                        rshift,
                        caps,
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

    #[allow(clippy::too_many_arguments)]
    fn translate_vk_to_text(
        vk: u32,
        scan: u32,
        ctrl: bool,
        alt: bool,
        shift: bool,
        lshift: bool,
        rshift: bool,
        caps: bool,
        fg_hwnd: HWND,
    ) -> Option<String> {
        unsafe {
            let mut pid = 0u32;
            let fg_tid = GetWindowThreadProcessId(fg_hwnd, Some(&mut pid));
            let mut tid = fg_tid;
            let mut gui = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(fg_tid, &mut gui).is_ok() && !gui.hwndFocus.0.is_null() {
                let mut fpid = 0u32;
                let focus_tid = GetWindowThreadProcessId(gui.hwndFocus, Some(&mut fpid));
                if focus_tid != 0 {
                    tid = focus_tid;
                }
            }
            let mut hkl = GetKeyboardLayout(tid);
            if hkl.0.is_null() {
                hkl = GetKeyboardLayout(0);
            }

            // Build keyboard state directly instead of calling GetKeyboardState() on a
            // background worker thread that has no attached input queue.
            let mut state = [0u8; 256];
            if shift {
                state[VK_SHIFT.0 as usize] = 0x80;
            }
            if lshift {
                state[VK_LSHIFT.0 as usize] = 0x80;
                state[VK_SHIFT.0 as usize] = 0x80;
            }
            if rshift {
                state[VK_RSHIFT.0 as usize] = 0x80;
                state[VK_SHIFT.0 as usize] = 0x80;
            }
            if ctrl {
                state[VK_CONTROL.0 as usize] = 0x80;
            }
            if alt {
                state[VK_MENU.0 as usize] = 0x80;
            }
            if caps {
                state[VK_CAPITAL.0 as usize] = 0x01;
            }

            let mut buf = [0u16; 8];
            let ret = ToUnicodeEx(
                vk,
                scan,
                &state,
                &mut buf,
                TOUNICODE_NO_STATE_CHANGE,
                Some(hkl),
            );
            if ret > 0 {
                let len = (ret as usize).min(buf.len());
                let text = String::from_utf16_lossy(&buf[..len]);
                if !text.is_empty() {
                    return Some(text);
                }
            }
            None
        }
    }

    fn handle_idle_or_fg_check(app: &AppHandle) {
        let fg_hwnd = unsafe { GetForegroundWindow() };
        let fg_val = fg_hwnd.0 as isize;
        let sb_hwnd = SUGGESTION_BAR_HWND.load(Ordering::Relaxed);
        let tracked = LAST_TARGET_HWND.load(Ordering::Relaxed);

        let fg_changed = fg_val != 0 && fg_val != sb_hwnd && tracked != 0 && fg_val != tracked;
        let timed_out = runtime()
            .lock()
            .ok()
            .and_then(|rt| rt.last_activity.map(|t| t.elapsed() >= IDLE_AUTO_HIDE))
            .unwrap_or(true);

        if fg_changed || timed_out {
            if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                hide_suggestions(app);
            } else if HAS_PREFIX.load(Ordering::Relaxed) {
                clear_prefix_only();
            }
        }
    }

    fn worker_loop(rx: mpsc::Receiver<HookEvent>) {
        loop {
            let ev = if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed)
                || HAS_PREFIX.load(Ordering::Relaxed)
            {
                match rx.recv_timeout(POLL_TICK) {
                    Ok(ev) => ev,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(app) = APP_HANDLE.get() {
                            handle_idle_or_fg_check(app);
                        }
                        continue;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            } else {
                match rx.recv() {
                    Ok(ev) => ev,
                    Err(_) => break,
                }
            };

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
                } else if HAS_PREFIX.load(Ordering::Relaxed) {
                    clear_prefix_only();
                }
                continue;
            }

            match ev {
                HookEvent::AcceptActive => {
                    accept_suggestion(app, None);
                    continue;
                }
                HookEvent::AcceptIndex(idx) => {
                    let chosen = runtime()
                        .lock()
                        .ok()
                        .and_then(|rt| rt.suggestions.get(idx).cloned());
                    if let Some(text) = chosen {
                        accept_suggestion(app, Some(&text));
                    }
                    continue;
                }
                HookEvent::MoveSelection(delta) => {
                    let snapshot = {
                        let Ok(mut rt) = runtime().lock() else {
                            continue;
                        };
                        let len = rt.suggestions.len();
                        if len == 0 {
                            continue;
                        }
                        let cur = rt.selected_index as isize;
                        let next = (cur + delta as isize).rem_euclid(len as isize) as usize;
                        rt.selected_index = next;
                        rt.last_activity = Some(std::time::Instant::now());
                        (
                            rt.prefix.clone(),
                            rt.suggestions.clone(),
                            next,
                            rt.last_segmented,
                            rt.last_code_detected,
                        )
                    };
                    push_suggestions_selection_update(
                        app,
                        &snapshot.0,
                        &snapshot.1,
                        snapshot.2,
                        snapshot.3,
                        snapshot.4,
                    );
                    continue;
                }
                HookEvent::MouseClick { x, y } => {
                    // Ignore clicks inside the suggestion bar rect so pill clicks accept cleanly
                    if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) && is_point_in_suggestion_bar(x, y)
                    {
                        continue;
                    }
                    if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                        hide_suggestions(app);
                    } else if HAS_PREFIX.load(Ordering::Relaxed) {
                        clear_prefix_only();
                    }
                    continue;
                }
                HookEvent::Key {
                    vk,
                    scan,
                    ctrl,
                    alt,
                    shift,
                    lshift,
                    rshift,
                    caps,
                    win,
                } => {
                    // Ignore bare modifier presses (especially Alt so user can hold Alt+Arrow/1..5!)
                    let is_bare_modifier = matches!(
                        vk as u16,
                        x if x == VK_MENU.0
                            || x == VK_LMENU.0
                            || x == VK_RMENU.0
                            || x == VK_SHIFT.0
                            || x == VK_LSHIFT.0
                            || x == VK_RSHIFT.0
                            || x == VK_CAPITAL.0
                    );
                    if is_bare_modifier {
                        continue;
                    }
                    // Navigation, other modifiers, or Escape/Enter/Space reset buffer
                    if ctrl || alt || win {
                        if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                            hide_suggestions(app);
                        } else {
                            clear_prefix_only();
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
                        } else {
                            clear_prefix_only();
                        }
                        continue;
                    }

                    let fg_hwnd = unsafe { GetForegroundWindow() };
                    if fg_hwnd.0.is_null() {
                        continue;
                    }
                    let fg_val = fg_hwnd.0 as isize;
                    let sb_hwnd = SUGGESTION_BAR_HWND.load(Ordering::Relaxed);
                    // Never overwrite target HWND or prefix when suggestion-bar itself is foreground
                    if sb_hwnd != 0 && fg_val == sb_hwnd {
                        continue;
                    }

                    let fg_switched = runtime()
                        .lock()
                        .map(|rt| rt.last_hwnd != 0 && rt.last_hwnd != fg_val)
                        .unwrap_or(false);
                    if fg_switched {
                        hide_suggestions(app);
                    }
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
                            rt.last_activity = None;
                            HAS_PREFIX.store(false, Ordering::SeqCst);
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
                    if let Some(ref p) = proc_name {
                        record_diag_meta(Some(p.clone()), None, None, None, None);
                    }

                    if vk == VK_BACK.0 as u32 {
                        let prefix_now = {
                            let Ok(mut rt) = runtime().lock() else {
                                continue;
                            };
                            rt.prefix.pop();
                            rt.last_activity = if rt.prefix.is_empty() {
                                None
                            } else {
                                Some(std::time::Instant::now())
                            };
                            rt.prefix.clone()
                        };
                        HAS_PREFIX.store(!prefix_now.is_empty(), Ordering::SeqCst);
                        update_suggestions_ui(app, fg_hwnd, &prefix_now, proc_name.as_deref());
                        continue;
                    }

                    let Some(text) = translate_vk_to_text(
                        vk, scan, ctrl, alt, shift, lshift, rshift, caps, fg_hwnd,
                    ) else {
                        continue;
                    };
                    if text.chars().all(is_word_char) {
                        let prefix_now = {
                            let Ok(mut rt) = runtime().lock() else {
                                continue;
                            };
                            for ch in text.chars() {
                                if rt.prefix.chars().count() < 40 {
                                    rt.prefix.push(ch);
                                }
                            }
                            rt.last_activity = Some(std::time::Instant::now());
                            rt.prefix.clone()
                        };
                        HAS_PREFIX.store(!prefix_now.is_empty(), Ordering::SeqCst);
                        update_suggestions_ui(app, fg_hwnd, &prefix_now, proc_name.as_deref());
                    } else if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                        hide_suggestions(app);
                    } else {
                        clear_prefix_only();
                    }
                }
            }
        }
    }

    fn push_suggestions_selection_update(
        app: &AppHandle,
        prefix: &str,
        suggestions: &[String],
        active_index: usize,
        segmented: bool,
        code_detected: bool,
    ) {
        if !SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
            return;
        }
        let payload = serde_json::json!({
            "input": prefix,
            "suggestions": suggestions,
            "active_index": active_index,
            "segmented": segmented,
            "code_detected": code_detected,
        });
        let json_str = payload
            .to_string()
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029");
        let app_eval = app.clone();
        let app_emit = app.clone();
        let _ = app.run_on_main_thread(move || {
            if !SUGGESTIONS_VISIBLE.load(Ordering::SeqCst) {
                return;
            }
            if let Some(win) = app_eval.get_webview_window(window_mgr::WIN_SUGGESTION_BAR) {
                let _ = win.eval(&format!(
                    "window.__hintSuggestions && window.__hintSuggestions({json_str});"
                ));
                let _ = app_emit.emit("hint://typing-suggestions", payload);
            }
        });
    }

    fn update_suggestions_ui(
        app: &AppHandle,
        fg_hwnd: HWND,
        prefix: &str,
        proc_name: Option<&str>,
    ) {
        if prefix.chars().count() < 2 {
            record_diag_meta(proc_name.map(str::to_string), Some(prefix), None, Some(0), None);
            if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                let hide_gen = SUGGESTIONS_GEN.fetch_add(1, Ordering::SeqCst) + 1;
                SUGGESTIONS_VISIBLE.store(false, Ordering::SeqCst);
                if let Ok(mut rt) = runtime().lock() {
                    rt.suggestions.clear();
                }
                hide_bar_window_guarded(app, hide_gen);
            }
            return;
        }
        let Some(state) = app.try_state::<crate::AppState>() else {
            return;
        };
        let res = typing::suggest_completions(&state.db, prefix, proc_name);
        record_diag_meta(
            res.app_name.clone().or_else(|| proc_name.map(str::to_string)),
            Some(prefix),
            None,
            Some(res.suggestions.len()),
            Some(&res.rule_mode),
        );
        if res.rule_mode == "block" || res.suggestions.is_empty() {
            let hide_gen = SUGGESTIONS_GEN.fetch_add(1, Ordering::SeqCst) + 1;
            SUGGESTIONS_VISIBLE.store(false, Ordering::SeqCst);
            if let Ok(mut rt) = runtime().lock() {
                rt.suggestions.clear();
            }
            hide_bar_window_guarded(app, hide_gen);
            return;
        }

        if let Ok(mut rt) = runtime().lock() {
            rt.suggestions = res.suggestions.clone();
            rt.selected_index = 0;
            rt.last_segmented = res.segmented.is_some();
            rt.last_code_detected = res.code_detected;
            rt.last_activity = Some(std::time::Instant::now());
        }
        let show_gen = SUGGESTIONS_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        SUGGESTIONS_VISIBLE.store(true, Ordering::SeqCst);

        let (x, y) = get_caret_screen_pos(fg_hwnd);
        let payload = serde_json::json!({
            "input": prefix,
            "suggestions": res.suggestions,
            "active_index": 0,
            "segmented": res.segmented.is_some(),
            "code_detected": res.code_detected,
        });
        let json_str = payload
            .to_string()
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029");
        let app_eval = app.clone();
        let app_emit = app.clone();
        let _ = app.run_on_main_thread(move || {
            // Generation + visibility guard ensures a delayed ShowWindow never overrides hide
            if SUGGESTIONS_GEN.load(Ordering::SeqCst) != show_gen
                || !SUGGESTIONS_VISIBLE.load(Ordering::SeqCst)
            {
                return;
            }
            if let Some(win) = app_eval.get_webview_window(window_mgr::WIN_SUGGESTION_BAR) {
                let (cx, cy) = clamp_to_virtual_screen(x, y, 460, 56);
                let _ = win.set_position(PhysicalPosition::new(cx, cy));
                if let Ok(raw_hwnd) = win.hwnd() {
                    let hwnd_val = raw_hwnd.0 as isize;
                    SUGGESTION_BAR_HWND.store(hwnd_val, Ordering::SeqCst);
                    unsafe {
                        let hwnd = HWND(raw_hwnd.0);
                        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                        let desired =
                            ex | (WS_EX_NOACTIVATE.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize);
                        if ex != desired {
                            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
                        }
                        if SUGGESTIONS_GEN.load(Ordering::SeqCst) != show_gen
                            || !SUGGESTIONS_VISIBLE.load(Ordering::SeqCst)
                        {
                            return;
                        }
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        let _ = SetWindowPos(
                            hwnd,
                            Some(HWND_TOPMOST),
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    }
                } else {
                    let _ = win.show();
                }
                if SUGGESTIONS_GEN.load(Ordering::SeqCst) == show_gen
                    && SUGGESTIONS_VISIBLE.load(Ordering::SeqCst)
                {
                    let _ = win.eval(&format!(
                        "window.__hintSuggestions && window.__hintSuggestions({json_str});"
                    ));
                    let _ = app_emit.emit("hint://typing-suggestions", payload);
                }
            }
        });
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
                let hook =
                    SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), None, 0).ok();
                HOOK_INSTALLED.store(hook.is_some(), Ordering::SeqCst);
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
                if let Some(h) = hook {
                    let _ = UnhookWindowsHookEx(h);
                }
                HOOK_INSTALLED.store(false, Ordering::SeqCst);
            });
    }
}

#[cfg(not(target_os = "windows"))]
mod win_hook {
    use super::*;
    pub fn spawn_worker(_app: AppHandle) {}
}

pub use win_hook::spawn_worker;
