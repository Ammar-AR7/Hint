use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicU8, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

use crate::typing;
use crate::window_mgr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorKind {
    Caret,
    FocusedBox,
    Cursor,
}

#[derive(Debug, Clone, Copy)]
pub struct CaretAnchor {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub kind: AnchorKind,
}

#[derive(Debug, Clone, Copy)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// Maps physical arrow keys to logical pill index movement depending on RTL vs LTR.
///   - LTR: Right -> +1 (next), Left -> -1 (prev)
///   - RTL: Right -> -1 (prev, towards visual right start), Left -> +1 (next, towards visual left)
pub fn map_arrow_delta(is_rtl: bool, is_right_arrow: bool) -> i32 {
    if is_rtl {
        if is_right_arrow { -1 } else { 1 }
    } else if is_right_arrow {
        1
    } else {
        -1
    }
}

// Configurable typing suggestion-bar shortcuts (lock-free atomics for WH_KEYBOARD_LL):
//   ACCEPT_MODE: 0=Tab, 1=Enter, 2=Ctrl+Space, 3=Alt+Space, 4=Ctrl+Enter, 5=Shift+Tab
//   NAV_MODE:    0=Alt+Arrows, 1=Ctrl+Arrows, 2=Ctrl+Shift+Arrows, 3=UpDown
static ACCEPT_MODE: AtomicU8 = AtomicU8::new(0);
static NAV_MODE: AtomicU8 = AtomicU8::new(0);

pub fn parse_accept_mode(spec: &str) -> u8 {
    match spec.trim() {
        "Enter" => 1,
        "Ctrl+Space" => 2,
        "Alt+Space" => 3,
        "Ctrl+Enter" => 4,
        "Shift+Tab" => 5,
        _ => 0,
    }
}

pub fn parse_nav_mode(spec: &str) -> u8 {
    match spec.trim() {
        "Ctrl+Arrows" => 1,
        "Ctrl+Shift+Arrows" => 2,
        "UpDown" => 3,
        _ => 0,
    }
}

pub fn set_typing_shortcuts(accept_key: &str, nav_mode: &str) {
    ACCEPT_MODE.store(parse_accept_mode(accept_key), Ordering::SeqCst);
    NAV_MODE.store(parse_nav_mode(nav_mode), Ordering::SeqCst);
}

pub fn load_shortcuts_from_db(db: &crate::db::Database) {
    let accept = db
        .get_setting("typing_accept_key")
        .unwrap_or_else(|| "Tab".into());
    let nav = db
        .get_setting("typing_nav_mode")
        .unwrap_or_else(|| "Alt+Arrows".into());
    set_typing_shortcuts(&accept, &nav);
}

pub fn shortcut_labels() -> (&'static str, &'static str, &'static str) {
    let accept_label = match ACCEPT_MODE.load(Ordering::Relaxed) {
        1 => "Enter",
        2 => "Ctrl+Space",
        3 => "Alt+Space",
        4 => "Ctrl+Enter",
        5 => "Shift+Tab",
        _ => "Tab",
    };
    let (nav_label, num_prefix) = match NAV_MODE.load(Ordering::Relaxed) {
        1 => ("Ctrl+←→", "Ctrl+"),
        2 => ("C+S+←→", "C+S+"),
        3 => ("↑↓", "Alt+"),
        _ => ("Alt+←→", "Alt+"),
    };
    (accept_label, nav_label, num_prefix)
}

pub fn matches_accept_key(mode: u8, vk: u32, ctrl: bool, alt: bool, shift: bool, win: bool) -> bool {
    if win {
        return false;
    }
    const VK_TAB_CODE: u32 = 0x09;
    const VK_RETURN_CODE: u32 = 0x0D;
    const VK_SPACE_CODE: u32 = 0x20;
    match mode {
        1 => vk == VK_RETURN_CODE && !ctrl && !alt && !shift,
        2 => vk == VK_SPACE_CODE && ctrl && !alt && !shift,
        3 => vk == VK_SPACE_CODE && alt && !ctrl && !shift,
        4 => vk == VK_RETURN_CODE && ctrl && !alt && !shift,
        5 => vk == VK_TAB_CODE && shift && !ctrl && !alt,
        _ => vk == VK_TAB_CODE && !ctrl && !alt && !shift,
    }
}

pub fn matches_nav_key(
    mode: u8,
    vk: u32,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
    is_rtl: bool,
) -> Option<i32> {
    if win {
        return None;
    }
    const VK_LEFT_CODE: u32 = 0x25;
    const VK_UP_CODE: u32 = 0x26;
    const VK_RIGHT_CODE: u32 = 0x27;
    const VK_DOWN_CODE: u32 = 0x28;
    match mode {
        1 => {
            if ctrl && !alt && !shift && (vk == VK_LEFT_CODE || vk == VK_RIGHT_CODE) {
                Some(map_arrow_delta(is_rtl, vk == VK_RIGHT_CODE))
            } else {
                None
            }
        }
        2 => {
            if ctrl && shift && !alt && (vk == VK_LEFT_CODE || vk == VK_RIGHT_CODE) {
                Some(map_arrow_delta(is_rtl, vk == VK_RIGHT_CODE))
            } else {
                None
            }
        }
        3 => {
            if !ctrl && !alt && !shift {
                if vk == VK_DOWN_CODE {
                    Some(1)
                } else if vk == VK_UP_CODE {
                    Some(-1)
                } else {
                    None
                }
            } else {
                None
            }
        }
        _ => {
            if alt && !ctrl && !shift && (vk == VK_LEFT_CODE || vk == VK_RIGHT_CODE) {
                Some(map_arrow_delta(is_rtl, vk == VK_RIGHT_CODE))
            } else {
                None
            }
        }
    }
}

pub fn matches_quick_num_key(
    mode: u8,
    vk: u32,
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
) -> Option<usize> {
    if win || !(0x31..=0x34).contains(&vk) {
        return None;
    }
    let ok = match mode {
        1 => ctrl && !alt && !shift,
        2 => ctrl && shift && !alt,
        _ => alt && !ctrl && !shift,
    };
    if ok {
        Some((vk - 0x31) as usize)
    } else {
        None
    }
}

/// Computes a non-overlapping screen position for the floating suggestion bar relative to
/// a caret, focused input box, or cursor anchor, flipping cleanly above when near bottom.
pub fn compute_bar_position(
    anchor: CaretAnchor,
    bar_w: i32,
    bar_h: i32,
    work: ScreenRect,
    is_rtl: bool,
) -> (i32, i32) {
    let gap = 10;
    let max_x = (work.right - bar_w - 8).max(work.left + 8);
    let min_y = work.top + 4;
    let max_y = (work.bottom - bar_h - 4).max(min_y);

    let raw_x = match anchor.kind {
        AnchorKind::Caret => {
            if is_rtl {
                anchor.right - bar_w + 48
            } else {
                anchor.left - 16
            }
        }
        AnchorKind::FocusedBox => {
            if is_rtl {
                anchor.right - bar_w
            } else {
                anchor.left
            }
        }
        AnchorKind::Cursor => {
            if is_rtl {
                anchor.right - bar_w + 48
            } else {
                anchor.left
            }
        }
    };

    let raw_y = match anchor.kind {
        AnchorKind::Caret => {
            let below = anchor.bottom + gap;
            if below + bar_h <= work.bottom - 4 {
                below
            } else {
                // Flip cleanly above the caret line — never overlap typed text!
                (anchor.top - bar_h - gap).max(min_y)
            }
        }
        AnchorKind::FocusedBox => {
            let box_h = (anchor.bottom - anchor.top).max(0);
            let below = anchor.bottom + gap;
            if box_h <= 260 && below + bar_h <= work.bottom - 4 {
                below
            } else if box_h <= 260 && anchor.top - bar_h - 8 >= min_y {
                // Electron/chat inputs near bottom of screen: float cleanly ABOVE the input box!
                anchor.top - bar_h - 8
            } else {
                (anchor.top - bar_h - 8).max(min_y)
            }
        }
        AnchorKind::Cursor => {
            let below = anchor.bottom + 24;
            if below + bar_h <= work.bottom - 4 {
                below
            } else {
                (anchor.top - bar_h - 20).max(min_y)
            }
        }
    };

    (raw_x.clamp(work.left + 8, max_x), raw_y.clamp(min_y, max_y))
}

fn text_has_arabic(s: &str) -> bool {
    s.chars().any(|c| {
        let code = c as u32;
        (0x0600..=0x06FF).contains(&code)
            || (0x0750..=0x077F).contains(&code)
            || (0x08A0..=0x08FF).contains(&code)
    })
}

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
    context_words: VecDeque<String>,
    suggestions: Vec<String>,
    selected_index: usize,
    last_segmented: bool,
    last_code_detected: bool,
    last_is_rtl: bool,
    last_hwnd: isize,
    last_proc: Option<String>,
    last_proc_check: Option<std::time::Instant>,
    last_activity: Option<std::time::Instant>,
}

impl TypingRuntime {
    fn push_context_word(&mut self, w: &str) {
        for tok in w.split_whitespace() {
            let clean = tok.trim();
            if clean.chars().count() >= 2 && clean.chars().count() <= 36 {
                self.context_words.push_back(clean.to_string());
                while self.context_words.len() > 4 {
                    self.context_words.pop_front();
                }
            }
        }
    }

    fn prev_pair(&self) -> (Option<String>, Option<String>) {
        let len = self.context_words.len();
        let prev1 = len.checked_sub(1).and_then(|i| self.context_words.get(i).cloned());
        let prev2 = len.checked_sub(2).and_then(|i| self.context_words.get(i).cloned());
        (prev2, prev1)
    }

    fn clear_all(&mut self) {
        self.prefix.clear();
        self.context_words.clear();
        self.suggestions.clear();
        self.selected_index = 0;
        self.last_activity = None;
    }
}

const BAR_WIDTH: i32 = 620;
const BAR_HEIGHT: i32 = 52;

static SUGGESTIONS_VISIBLE: AtomicBool = AtomicBool::new(false);
static HAS_PREFIX: AtomicBool = AtomicBool::new(false);
static CURRENT_IS_RTL: AtomicBool = AtomicBool::new(false);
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
pub fn reset_on_click(click_x: i32, click_y: i32) {
    if let Some(tx) = EVENT_TX.get() {
        if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) || HAS_PREFIX.load(Ordering::Relaxed) {
            let _ = tx.send(HookEvent::MouseClick {
                x: click_x,
                y: click_y,
            });
        }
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
        rt.clear_all();
    }
    hide_bar_window_guarded(app, hide_gen);
}

pub fn accept_suggestion(app: &AppHandle, chosen_text: Option<&str>) {
    let (prefix_len, text_to_insert, target_hwnd, prev2, prev1) = {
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
        let (p2, p1) = rt.prev_pair();
        let hwnd = LAST_TARGET_HWND.load(Ordering::SeqCst);
        rt.prefix.clear();
        rt.suggestions.clear();
        rt.selected_index = 0;
        rt.last_activity = Some(std::time::Instant::now());
        rt.push_context_word(&selected);
        (plen, selected, hwnd, p2, p1)
    };

    // Learn accepted word + context (skipping blocked apps)
    if let Some(state) = app.try_state::<crate::AppState>() {
        let is_blocked = diag_meta()
            .lock()
            .map(|m| m.last_rule_mode == "block")
            .unwrap_or(false);
        if !is_blocked {
            if let Some(first_tok) = text_to_insert.split_whitespace().next() {
                let _ = state
                    .db
                    .record_typed_word(prev2.as_deref(), prev1.as_deref(), first_tok);
            }
        }
    }

    let hide_gen = SUGGESTIONS_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    SUGGESTIONS_VISIBLE.store(false, Ordering::SeqCst);
    HAS_PREFIX.store(false, Ordering::SeqCst);
    record_diag_meta(None, None, Some(prefix_len), Some(0), None);
    hide_bar_window_guarded(app, hide_gen);

    // When accepting a next-word suggestion right after Space (plen == 0), append trailing space
    let insert_payload = if prefix_len == 0 {
        format!("{text_to_insert} ")
    } else {
        text_to_insert
    };

    #[cfg(target_os = "windows")]
    std::thread::spawn(move || {
        send_completion_text(target_hwnd, prefix_len, &insert_payload);
    });
    #[cfg(not(target_os = "windows"))]
    let _ = (prefix_len, insert_payload, target_hwnd);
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
                std::thread::sleep(std::time::Duration::from_millis(30));
            } else {
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
        } else {
            std::thread::sleep(std::time::Duration::from_millis(8));
        }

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
            std::thread::sleep(std::time::Duration::from_millis(12));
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
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        ClientToScreen, GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Ole::{
        SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
        SafeArrayUnaccessData,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomationTextPattern, IUIAutomationTextPattern2,
        UIA_TextPattern2Id, UIA_TextPatternId,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetKeyState, GetKeyboardLayout, ToUnicodeEx, VK_BACK, VK_CAPITAL,
        VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_LMENU, VK_LSHIFT,
        VK_LWIN, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN,
        VK_SHIFT, VK_SPACE, VK_UP,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetSystemMetrics,
        GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, PeekMessageW,
        SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW, ShowWindow, UnhookWindowsHookEx,
        GUITHREADINFO, GWL_EXSTYLE, HWND_TOPMOST, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE,
        SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
        WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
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

    fn get_monitor_work_area(x: i32, y: i32) -> ScreenRect {
        unsafe {
            let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                return ScreenRect {
                    left: mi.rcWork.left,
                    top: mi.rcWork.top,
                    right: mi.rcWork.right,
                    bottom: mi.rcWork.bottom,
                };
            }
            ScreenRect {
                left: 0,
                top: 0,
                right: GetSystemMetrics(SM_CXSCREEN).max(BAR_WIDTH + 16),
                bottom: GetSystemMetrics(SM_CYSCREEN).max(BAR_HEIGHT + 48),
            }
        }
    }

    fn clear_all_state() {
        HAS_PREFIX.store(false, Ordering::SeqCst);
        if let Ok(mut rt) = runtime().lock() {
            rt.clear_all();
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

                if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                    let nav_mode = NAV_MODE.load(Ordering::Relaxed);
                    let accept_mode = ACCEPT_MODE.load(Ordering::Relaxed);
                    let is_rtl = CURRENT_IS_RTL.load(Ordering::Relaxed);

                    if let Some(delta) = matches_nav_key(nav_mode, kb.vkCode, ctrl, alt, shift, win, is_rtl) {
                        if let Some(tx) = EVENT_TX.get() {
                            let _ = tx.send(HookEvent::MoveSelection(delta));
                        }
                        return LRESULT(1);
                    }
                    if let Some(idx) = matches_quick_num_key(nav_mode, kb.vkCode, ctrl, alt, shift, win) {
                        if let Some(tx) = EVENT_TX.get() {
                            let _ = tx.send(HookEvent::AcceptIndex(idx));
                        }
                        return LRESULT(1);
                    }
                    if matches_accept_key(accept_mode, kb.vkCode, ctrl, alt, shift, win) {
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

    unsafe fn rect_from_safearray(psa: *mut windows::Win32::System::Com::SAFEARRAY) -> Option<CaretAnchor> {
        if psa.is_null() {
            return None;
        }
        let lb = SafeArrayGetLBound(psa, 1).ok()?;
        let ub = SafeArrayGetUBound(psa, 1).ok()?;
        let count = ub - lb + 1;
        let mut res = None;
        if count >= 4 {
            let mut ptr = std::ptr::null_mut();
            if SafeArrayAccessData(psa, &mut ptr).is_ok() && !ptr.is_null() {
                let vals = std::slice::from_raw_parts(ptr as *const f64, count as usize);
                // Use the last rect if multiple rects exist (caret end of selection)
                let base = if count >= 8 { (count as usize / 4 - 1) * 4 } else { 0 };
                let x = vals[base];
                let y = vals[base + 1];
                let w = vals[base + 2];
                let h = vals[base + 3];
                if x.is_finite() && y.is_finite() && w.is_finite() && h.is_finite() && h > 4.0 && h < 200.0 {
                    res = Some(CaretAnchor {
                        left: x.round() as i32,
                        top: y.round() as i32,
                        right: (x + w.max(2.0)).round() as i32,
                        bottom: (y + h).round() as i32,
                        kind: AnchorKind::Caret,
                    });
                }
                let _ = SafeArrayUnaccessData(psa);
            }
        }
        let _ = SafeArrayDestroy(psa);
        res
    }

    fn get_uia_caret_anchor(uia: &IUIAutomation) -> Option<CaretAnchor> {
        unsafe {
            let elem = uia.GetFocusedElement().ok()?;
            // 1) TextPattern2::GetCaretRange (Chrome, Edge, Electron, VS Code, Antigravity)
            if let Ok(tp2) = elem.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id)
            {
                let mut is_active = windows::core::BOOL(0);
                if let Ok(range) = tp2.GetCaretRange(&mut is_active) {
                    if let Ok(psa) = range.GetBoundingRectangles() {
                        if let Some(anchor) = rect_from_safearray(psa) {
                            return Some(anchor);
                        }
                    }
                }
            }
            // 2) TextPattern::GetSelection
            if let Ok(tp) = elem.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
                if let Ok(arr) = tp.GetSelection() {
                    let len = arr.Length().unwrap_or(0);
                    if len > 0 {
                        if let Ok(range) = arr.GetElement(0) {
                            if let Ok(psa) = range.GetBoundingRectangles() {
                                if let Some(anchor) = rect_from_safearray(psa) {
                                    return Some(anchor);
                                }
                            }
                        }
                    }
                }
            }
            // 3) Focused input element bounding box (float cleanly ABOVE bottom-of-screen chat boxes!)
            if let Ok(r) = elem.CurrentBoundingRectangle() {
                let w = r.right - r.left;
                let h = r.bottom - r.top;
                if w > 30 && h > 16 && h <= 260 {
                    return Some(CaretAnchor {
                        left: r.left,
                        top: r.top,
                        right: r.right,
                        bottom: r.bottom,
                        kind: AnchorKind::FocusedBox,
                    });
                }
            }
        }
        None
    }

    fn get_caret_anchor(fg_hwnd: HWND, uia: Option<&IUIAutomation>) -> CaretAnchor {
        // Tier 1: Win32 native caret (Notepad, Word, Win32 Edit controls)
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
                let mut tl = POINT {
                    x: gui.rcCaret.left,
                    y: gui.rcCaret.top,
                };
                let mut br = POINT {
                    x: gui.rcCaret.right,
                    y: gui.rcCaret.bottom,
                };
                if ClientToScreen(gui.hwndCaret, &mut tl).as_bool()
                    && ClientToScreen(gui.hwndCaret, &mut br).as_bool()
                {
                    return CaretAnchor {
                        left: tl.x,
                        top: tl.y,
                        right: br.x.max(tl.x + 2),
                        bottom: br.y.max(tl.y + 16),
                        kind: AnchorKind::Caret,
                    };
                }
            }
        }

        // Tier 2: Windows UI Automation (Electron, Chrome, Edge, VS Code, Antigravity)
        if let Some(u) = uia {
            if let Some(anchor) = get_uia_caret_anchor(u) {
                return anchor;
            }
        }

        // Tier 3: Mouse cursor fallback
        let cursor = window_mgr::get_cursor_position();
        CaretAnchor {
            left: cursor.x,
            top: cursor.y,
            right: cursor.x + 2,
            bottom: cursor.y + 2,
            kind: AnchorKind::Cursor,
        }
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
                clear_all_state();
            }
        }
    }

    fn learn_word_if_allowed(app: &AppHandle, prev2: Option<&str>, prev1: Option<&str>, word: &str, rule_mode: &str) {
        if rule_mode == "block" || word.trim().chars().count() < 2 {
            return;
        }
        if let Some(state) = app.try_state::<crate::AppState>() {
            let _ = state.db.record_typed_word(prev2, prev1, word);
        }
    }

    fn worker_loop(rx: mpsc::Receiver<HookEvent>) {
        // Initialize COM once on the typing worker thread for UI Automation caret tracking
        let uia: Option<IUIAutomation> = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()
        };

        let mut pending_event: Option<HookEvent> = None;

        loop {
            let ev = if let Some(p) = pending_event.take() {
                p
            } else if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed)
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
                    clear_all_state();
                }
                continue;
            }

            match ev {
                HookEvent::AcceptActive => {
                    accept_suggestion(app, None);
                }
                HookEvent::AcceptIndex(idx) => {
                    let chosen = runtime()
                        .lock()
                        .ok()
                        .and_then(|rt| rt.suggestions.get(idx).cloned());
                    if let Some(text) = chosen {
                        accept_suggestion(app, Some(&text));
                    }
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
                            rt.last_is_rtl,
                        )
                    };
                    push_suggestions_selection_update(
                        app,
                        &snapshot.0,
                        &snapshot.1,
                        snapshot.2,
                        snapshot.3,
                        snapshot.4,
                        snapshot.5,
                    );
                }
                HookEvent::MouseClick { x, y } => {
                    if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) && is_point_in_suggestion_bar(x, y)
                    {
                        continue;
                    }
                    if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                        hide_suggestions(app);
                    } else if HAS_PREFIX.load(Ordering::Relaxed) {
                        clear_all_state();
                    }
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
                    if ctrl || alt || win {
                        if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                            hide_suggestions(app);
                        } else {
                            clear_all_state();
                        }
                        continue;
                    }

                    let fg_hwnd = unsafe { GetForegroundWindow() };
                    if fg_hwnd.0.is_null() {
                        continue;
                    }
                    let fg_val = fg_hwnd.0 as isize;
                    let sb_hwnd = SUGGESTION_BAR_HWND.load(Ordering::Relaxed);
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

                    let proc_name = {
                        let Ok(mut rt) = runtime().lock() else {
                            continue;
                        };
                        if rt.last_hwnd != fg_val {
                            rt.clear_all();
                            rt.last_hwnd = fg_val;
                            rt.last_proc_check = None;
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

                    let current_rule = diag_meta()
                        .lock()
                        .map(|m| m.last_rule_mode.clone())
                        .unwrap_or_default();

                    // Space: learn finished word + push to rolling context + trigger next-word predictions!
                    if vk == VK_SPACE.0 as u32 {
                        let (finished, prev2, prev1, has_ctx) = {
                            let Ok(mut rt) = runtime().lock() else {
                                continue;
                            };
                            let (p2, p1) = rt.prev_pair();
                            let w = std::mem::take(&mut rt.prefix);
                            if !w.is_empty() {
                                rt.push_context_word(&w);
                            }
                            rt.last_activity = Some(std::time::Instant::now());
                            (w, p2, p1, !rt.context_words.is_empty())
                        };
                        HAS_PREFIX.store(false, Ordering::SeqCst);
                        if !finished.is_empty() {
                            learn_word_if_allowed(
                                app,
                                prev2.as_deref(),
                                prev1.as_deref(),
                                &finished,
                                &current_rule,
                            );
                        }
                        if has_ctx && current_rule != "block" {
                            // Coalesce if user already started typing the next word!
                            if let Ok(next_ev) = rx.try_recv() {
                                pending_event = Some(next_ev);
                                continue;
                            }
                            update_suggestions_ui(
                                app,
                                fg_hwnd,
                                uia.as_ref(),
                                "",
                                proc_name.as_deref(),
                            );
                        } else if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                            hide_suggestions_keep_context(app);
                        }
                        continue;
                    }

                    // Enter: learn current word, then reset sentence context cleanly
                    if vk == VK_RETURN.0 as u32 {
                        let (finished, prev2, prev1) = {
                            let Ok(mut rt) = runtime().lock() else {
                                continue;
                            };
                            let (p2, p1) = rt.prev_pair();
                            let w = rt.prefix.clone();
                            rt.clear_all();
                            (w, p2, p1)
                        };
                        if !finished.is_empty() {
                            learn_word_if_allowed(
                                app,
                                prev2.as_deref(),
                                prev1.as_deref(),
                                &finished,
                                &current_rule,
                            );
                        }
                        hide_suggestions(app);
                        continue;
                    }

                    let reset_key = matches!(
                        vk as u16,
                        x if x == VK_ESCAPE.0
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
                        hide_suggestions(app);
                        continue;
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
                        // Burst coalesce
                        if let Ok(next_ev) = rx.try_recv() {
                            if matches!(next_ev, HookEvent::Key { .. }) {
                                pending_event = Some(next_ev);
                                continue;
                            }
                            pending_event = Some(next_ev);
                        }
                        update_suggestions_ui(
                            app,
                            fg_hwnd,
                            uia.as_ref(),
                            &prefix_now,
                            proc_name.as_deref(),
                        );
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

                        // Burst coalescing: if more keystrokes are already queued, process them first
                        // so UIA caret query + bar repositioning jumps directly to the latest position!
                        if let Ok(next_ev) = rx.try_recv() {
                            let keep_coalescing = matches!(
                                next_ev,
                                HookEvent::Key {
                                    ctrl: false,
                                    alt: false,
                                    win: false,
                                    ..
                                }
                            );
                            pending_event = Some(next_ev);
                            if keep_coalescing {
                                continue;
                            }
                        }

                        update_suggestions_ui(
                            app,
                            fg_hwnd,
                            uia.as_ref(),
                            &prefix_now,
                            proc_name.as_deref(),
                        );
                    } else if text.chars().any(|c| matches!(c, '.' | '!' | '?' | '؟' | '\n')) {
                        hide_suggestions(app);
                    } else {
                        hide_suggestions_keep_context(app);
                    }
                }
            }
        }
    }

    fn hide_suggestions_keep_context(app: &AppHandle) {
        let hide_gen = SUGGESTIONS_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        SUGGESTIONS_VISIBLE.store(false, Ordering::SeqCst);
        HAS_PREFIX.store(false, Ordering::SeqCst);
        if let Ok(mut rt) = runtime().lock() {
            rt.prefix.clear();
            rt.suggestions.clear();
            rt.selected_index = 0;
        }
        hide_bar_window_guarded(app, hide_gen);
    }

    fn push_suggestions_selection_update(
        app: &AppHandle,
        prefix: &str,
        suggestions: &[String],
        active_index: usize,
        segmented: bool,
        code_detected: bool,
        is_rtl: bool,
    ) {
        if !SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
            return;
        }
        let (accept_label, nav_label, num_prefix) = shortcut_labels();
        let payload = serde_json::json!({
            "input": prefix,
            "suggestions": suggestions,
            "active_index": active_index,
            "segmented": segmented,
            "code_detected": code_detected,
            "is_rtl": is_rtl,
            "accept_label": accept_label,
            "nav_label": nav_label,
            "num_prefix": num_prefix,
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
        uia: Option<&IUIAutomation>,
        prefix: &str,
        proc_name: Option<&str>,
    ) {
        let (prev2, prev1) = runtime()
            .lock()
            .map(|rt| rt.prev_pair())
            .unwrap_or((None, None));
        let prefix_len = prefix.chars().count();

        if prefix_len == 0 && prev1.is_none() {
            hide_suggestions_keep_context(app);
            return;
        }
        if prefix_len == 1 && prev1.is_none() {
            record_diag_meta(proc_name.map(str::to_string), Some(prefix), None, Some(0), None);
            if SUGGESTIONS_VISIBLE.load(Ordering::Relaxed) {
                hide_suggestions_keep_context(app);
            }
            return;
        }

        let Some(state) = app.try_state::<crate::AppState>() else {
            return;
        };
        let res = typing::suggest_completions_with_context(
            &state.db,
            prefix,
            prev2.as_deref(),
            prev1.as_deref(),
            proc_name,
        );
        record_diag_meta(
            res.app_name.clone().or_else(|| proc_name.map(str::to_string)),
            Some(prefix),
            None,
            Some(res.suggestions.len()),
            Some(&res.rule_mode),
        );
        if res.rule_mode == "block" || res.suggestions.is_empty() {
            hide_suggestions_keep_context(app);
            return;
        }

        let is_rtl = text_has_arabic(prefix)
            || res
                .suggestions
                .first()
                .map(|s| text_has_arabic(s))
                .unwrap_or(false);
        CURRENT_IS_RTL.store(is_rtl, Ordering::SeqCst);

        if let Ok(mut rt) = runtime().lock() {
            rt.suggestions = res.suggestions.clone();
            rt.selected_index = 0;
            rt.last_segmented = res.segmented.is_some();
            rt.last_code_detected = res.code_detected;
            rt.last_is_rtl = is_rtl;
            rt.last_activity = Some(std::time::Instant::now());
        }
        let show_gen = SUGGESTIONS_GEN.fetch_add(1, Ordering::SeqCst) + 1;
        SUGGESTIONS_VISIBLE.store(true, Ordering::SeqCst);

        let anchor = get_caret_anchor(fg_hwnd, uia);
        let work = get_monitor_work_area(anchor.left, anchor.bottom);
        let (cx, cy) = compute_bar_position(anchor, BAR_WIDTH, BAR_HEIGHT, work, is_rtl);

        let (accept_label, nav_label, num_prefix) = shortcut_labels();
        let payload = serde_json::json!({
            "input": prefix,
            "suggestions": res.suggestions,
            "active_index": 0,
            "segmented": res.segmented.is_some(),
            "code_detected": res.code_detected,
            "is_rtl": is_rtl,
            "accept_label": accept_label,
            "nav_label": nav_label,
            "num_prefix": num_prefix,
        });
        let json_str = payload
            .to_string()
            .replace('\u{2028}', "\\u2028")
            .replace('\u{2029}', "\\u2029");
        let app_eval = app.clone();
        let app_emit = app.clone();
        let _ = app.run_on_main_thread(move || {
            if SUGGESTIONS_GEN.load(Ordering::SeqCst) != show_gen
                || !SUGGESTIONS_VISIBLE.load(Ordering::SeqCst)
            {
                return;
            }
            if let Some(win) = app_eval.get_webview_window(window_mgr::WIN_SUGGESTION_BAR) {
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
                        // Atomic move + z-order update (no SWP_NOMOVE!) so fast typing tracks caret immediately
                        let _ = SetWindowPos(
                            hwnd,
                            Some(HWND_TOPMOST),
                            cx,
                            cy,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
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
