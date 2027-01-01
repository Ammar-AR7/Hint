use std::collections::HashSet;
use std::sync::{mpsc, Mutex, OnceLock};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::window_mgr;

pub const DEFAULT_INSTANT_TRANSLATE: &str = "Alt+Q";
pub const DEFAULT_OCR_CAPTURE: &str = "Ctrl+Shift+O";
pub const DEFAULT_TOGGLE_WINDOW: &str = "Ctrl+Alt+H";
pub const DEFAULT_TOGGLE_TYPING: &str = "Ctrl+Shift+T";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalShortcutsConfig {
    pub enabled: bool,
    pub instant_translate: String,
    pub ocr_capture: String,
    pub toggle_window: String,
    pub toggle_typing: String,
}

impl Default for GlobalShortcutsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            instant_translate: DEFAULT_INSTANT_TRANSLATE.to_string(),
            ocr_capture: DEFAULT_OCR_CAPTURE.to_string(),
            toggle_window: DEFAULT_TOGGLE_WINDOW.to_string(),
            toggle_typing: DEFAULT_TOGGLE_TYPING.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ShortcutBindState {
    pub shortcut: String,
    pub active: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GlobalShortcutsStatus {
    pub enabled: bool,
    pub instant_translate: ShortcutBindState,
    pub ocr_capture: ShortcutBindState,
    pub toggle_window: ShortcutBindState,
    pub toggle_typing: ShortcutBindState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutActionEvent {
    pub action: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub modifiers: u32,
    pub vk: u32,
}

const MOD_ALT_FLAG: u32 = 0x0001;
const MOD_CONTROL_FLAG: u32 = 0x0002;
const MOD_SHIFT_FLAG: u32 = 0x0004;
const MOD_WIN_FLAG: u32 = 0x0008;
const MOD_NOREPEAT_FLAG: u32 = 0x4000;

pub fn default_shortcut_for(action_id: &str) -> Option<&'static str> {
    match action_id {
        "instant_translate" => Some(DEFAULT_INSTANT_TRANSLATE),
        "ocr_capture" => Some(DEFAULT_OCR_CAPTURE),
        "toggle_window" => Some(DEFAULT_TOGGLE_WINDOW),
        "toggle_typing" => Some(DEFAULT_TOGGLE_TYPING),
        _ => None,
    }
}

pub fn canonical_mouse_button(token: &str) -> Option<&'static str> {
    match token.to_ascii_lowercase().as_str() {
        "click" | "leftclick" | "lclick" | "mouse1" => Some("leftclick"),
        "rightclick" | "rclick" | "mouse2" => Some("rightclick"),
        "middleclick" | "mclick" | "mouse3" => Some("middleclick"),
        _ => None,
    }
}

pub fn is_mouse_token(token: &str) -> bool {
    canonical_mouse_button(token).is_some()
}

pub fn parse_mouse_shortcut_canonical(raw: &str) -> Option<(u32, &'static str)> {
    let mut modifiers: u32 = 0;
    let mut button: Option<&'static str> = None;
    for token in raw.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => modifiers |= MOD_CONTROL_FLAG,
            "alt" => modifiers |= MOD_ALT_FLAG,
            "shift" => modifiers |= MOD_SHIFT_FLAG,
            "win" | "super" | "meta" => modifiers |= MOD_WIN_FLAG,
            other => {
                if let Some(btn) = canonical_mouse_button(other) {
                    button = Some(btn);
                } else {
                    return None;
                }
            }
        }
    }
    button.filter(|_| modifiers != 0).map(|btn| (modifiers, btn))
}

pub fn is_mouse_shortcut(raw: &str) -> bool {
    raw.split('+')
        .map(str::trim)
        .any(|tok| is_mouse_token(tok))
}

pub fn parse_shortcut_spec(raw: &str) -> Result<Option<ParsedHotkey>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    let mut modifiers: u32 = 0;
    let mut vk: Option<u32> = None;
    let mut has_mouse = false;

    for token in trimmed.split('+').map(str::trim).filter(|s| !s.is_empty()) {
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => modifiers |= MOD_CONTROL_FLAG,
            "alt" => modifiers |= MOD_ALT_FLAG,
            "shift" => modifiers |= MOD_SHIFT_FLAG,
            "win" | "super" | "meta" => modifiers |= MOD_WIN_FLAG,
            other if is_mouse_token(other) => {
                if has_mouse || vk.is_some() {
                    return Err(format!("Shortcut '{trimmed}' cannot have multiple main keys"));
                }
                has_mouse = true;
            }
            other => {
                if vk.is_some() || has_mouse {
                    return Err(format!("Shortcut '{trimmed}' cannot have multiple main keys"));
                }
                vk = Some(parse_virtual_key(other)?);
            }
        }
    }

    if has_mouse {
        if modifiers == 0 {
            return Err("Mouse shortcuts require a modifier key (Ctrl, Alt, Shift, or Win)".into());
        }
        // Valid mouse+modifier shortcut (handled via pointer/context listener instead of RegisterHotKey)
        return Ok(None);
    }

    let key = vk.ok_or_else(|| format!("Shortcut '{trimmed}' is missing a main key"))?;
    let is_function_key = (0x70..=0x7B).contains(&key);
    if modifiers == 0 && !is_function_key {
        return Err("Include at least Ctrl, Alt, Shift, or Win (or use F1-F12)".into());
    }

    Ok(Some(ParsedHotkey {
        modifiers: modifiers | MOD_NOREPEAT_FLAG,
        vk: key,
    }))
}

fn parse_virtual_key(token: &str) -> Result<u32, String> {
    if token.len() == 1 {
        let ch = token.chars().next().unwrap().to_ascii_uppercase();
        if ch.is_ascii_alphanumeric() {
            return Ok(ch as u32);
        }
    }
    match token {
        "f1" => Ok(0x70),
        "f2" => Ok(0x71),
        "f3" => Ok(0x72),
        "f4" => Ok(0x73),
        "f5" => Ok(0x74),
        "f6" => Ok(0x75),
        "f7" => Ok(0x76),
        "f8" => Ok(0x77),
        "f9" => Ok(0x78),
        "f10" => Ok(0x79),
        "f11" => Ok(0x7A),
        "f12" => Ok(0x7B),
        "space" => Ok(0x20),
        "enter" | "return" => Ok(0x0D),
        "tab" => Ok(0x09),
        "insert" | "ins" => Ok(0x2D),
        "delete" | "del" => Ok(0x2E),
        "home" => Ok(0x24),
        "end" => Ok(0x23),
        "pageup" | "pgup" => Ok(0x21),
        "pagedown" | "pgdn" => Ok(0x22),
        "left" | "arrowleft" => Ok(0x25),
        "up" | "arrowup" => Ok(0x26),
        "right" | "arrowright" => Ok(0x27),
        "down" | "arrowdown" => Ok(0x28),
        "pause" => Ok(0x13),
        _ => Err(format!("Unsupported shortcut key '{token}'")),
    }
}

pub fn detect_conflicts(cfg: &GlobalShortcutsConfig) -> Vec<String> {
    let entries = [
        ("instant_translate", &cfg.instant_translate),
        ("ocr_capture", &cfg.ocr_capture),
        ("toggle_window", &cfg.toggle_window),
        ("toggle_typing", &cfg.toggle_typing),
    ];
    let mut seen_keys: HashSet<(u32, u32)> = HashSet::new();
    let mut seen_mouse: HashSet<(u32, &'static str)> = HashSet::new();
    let mut conflicts = Vec::new();
    for (action, spec) in entries {
        if let Some(canon) = parse_mouse_shortcut_canonical(spec) {
            if !seen_mouse.insert(canon) {
                conflicts.push(format!("{action}:{spec}"));
            }
        } else if let Ok(Some(parsed)) = parse_shortcut_spec(spec) {
            let key = (parsed.modifiers, parsed.vk);
            if !seen_keys.insert(key) {
                conflicts.push(format!("{action}:{spec}"));
            }
        }
    }
    conflicts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mouse_and_keyboard_shortcuts() {
        assert!(is_mouse_shortcut("Alt+RightClick"));
        assert!(is_mouse_shortcut("Alt+LeftClick"));
        assert!(is_mouse_shortcut("Ctrl+Click"));
        assert!(!is_mouse_shortcut("Alt+Q"));
        assert_eq!(parse_shortcut_spec("Alt+RightClick"), Ok(None));
        assert!(parse_shortcut_spec("RightClick").is_err());
        assert!(parse_shortcut_spec("Alt+Q").unwrap().is_some());
    }

    #[test]
    fn detects_canonical_mouse_shortcut_conflicts() {
        let cfg = GlobalShortcutsConfig {
            enabled: true,
            instant_translate: "Alt+RightClick".into(),
            ocr_capture: "RClick+Alt".into(),
            toggle_window: "Ctrl+Alt+H".into(),
            toggle_typing: "Ctrl+Shift+T".into(),
        };
        let conflicts = detect_conflicts(&cfg);
        assert_eq!(conflicts.len(), 1);
        assert!(conflicts[0].starts_with("ocr_capture:"));
    }
}

#[cfg(target_os = "windows")]
mod win_hotkeys {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, RegisterHotKey, SendInput, UnregisterHotKey, HOT_KEY_MODIFIERS, INPUT,
        INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL,
        VK_LMENU, VK_LSHIFT, VK_MENU, VK_RMENU, VK_RSHIFT,
        VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, PeekMessageW, PostThreadMessageW, SetWindowsHookExW,
        UnhookWindowsHookEx, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, WH_MOUSE_LL, WM_APP, WM_HOTKEY,
        WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_QUIT, WM_RBUTTONDOWN,
        WM_RBUTTONUP,
    };

    const ID_INSTANT_TRANSLATE: i32 = 1;
    const ID_OCR_CAPTURE: i32 = 2;
    const ID_TOGGLE_WINDOW: i32 = 3;
    const ID_TOGGLE_TYPING: i32 = 4;
    const WM_RELOAD_HOTKEYS: u32 = WM_APP + 55;
    const CF_UNICODETEXT: u32 = 13;

    #[link(name = "user32")]
    extern "system" {
        fn GetClipboardSequenceNumber() -> u32;
        fn OpenClipboard(hwnd_new_owner: *mut std::ffi::c_void) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(u_format: u32) -> *mut std::ffi::c_void;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(h_mem: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        fn GlobalUnlock(h_mem: *mut std::ffi::c_void) -> i32;
        fn GlobalSize(h_mem: *mut std::ffi::c_void) -> usize;
    }

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    struct GlobalLockGuard(*mut std::ffi::c_void);
    impl Drop for GlobalLockGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = GlobalUnlock(self.0);
            }
        }
    }

    struct InFlightGuard(&'static AtomicBool);
    impl Drop for InFlightGuard {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }

    fn clipboard_seq() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    fn read_clipboard_unicode() -> Option<String> {
        unsafe {
            let mut opened = false;
            for _ in 0..5 {
                if OpenClipboard(std::ptr::null_mut()) != 0 {
                    opened = true;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            if !opened {
                return None;
            }
            let _clip_guard = ClipboardGuard;

            let handle = GetClipboardData(CF_UNICODETEXT);
            if handle.is_null() {
                return None;
            }
            let ptr = GlobalLock(handle) as *const u16;
            if ptr.is_null() {
                return None;
            }
            let _lock_guard = GlobalLockGuard(handle);

            let byte_size = GlobalSize(handle);
            let max_units = byte_size / std::mem::size_of::<u16>();
            if max_units == 0 {
                return None;
            }
            let slice = std::slice::from_raw_parts(ptr, max_units);
            let len = slice.iter().position(|&u| u == 0).unwrap_or(slice.len());
            if len == 0 {
                return None;
            }
            let text = String::from_utf16_lossy(&slice[..len]).trim().to_string();
            if text.is_empty() {
                None
            } else {
                Some(text)
            }
        }
    }

    fn wait_for_trigger_release() {
        // Brief pause for modifier release; mouse button itself is swallowed on match
        std::thread::sleep(std::time::Duration::from_millis(25));
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(90);
        while std::time::Instant::now() < deadline {
            let busy = unsafe {
                let is_down = |vk: VIRTUAL_KEY| (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0;
                is_down(VK_MENU) || is_down(VK_SHIFT)
            };
            if !busy {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    static CAPTURE_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
    static SWALLOW_NEXT_UP_MSG: std::sync::atomic::AtomicU32 =
        std::sync::atomic::AtomicU32::new(0);

    fn clean_point_text(raw: &str) -> Option<String> {
        let trimmed = raw
            .trim()
            .trim_matches(|c: char| {
                !c.is_alphanumeric()
                    && !('\u{0600}'..='\u{06FF}').contains(&c)
                    && c != '-'
                    && c != '_'
            });
        let char_len = trimmed.chars().count();
        if char_len < 2 || char_len > 64 {
            return None;
        }
        if trimmed.split_whitespace().count() > 4 {
            return None;
        }
        Some(trimmed.to_string())
    }

    /// Tries to read the word directly under `(x, y)` via Windows UI Automation
    /// (`ElementFromPoint` -> `TextPattern::RangeFromPoint` -> `ExpandToEnclosingUnit(Word)`).
    fn capture_word_at_point_uia(x: i32, y: i32) -> Option<String> {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        };
        use windows::Win32::UI::Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationTextPattern, TextUnit_Word,
            UIA_TextPatternId,
        };

        unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let should_uninit = hr.is_ok();
            let result = (|| -> Option<String> {
                let uia: IUIAutomation =
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
                let elem = uia.ElementFromPoint(POINT { x, y }).ok()?;

                if let Ok(pat) = elem.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId) {
                    if let Ok(range) = pat.RangeFromPoint(POINT { x, y }) {
                        if range.ExpandToEnclosingUnit(TextUnit_Word).is_ok() {
                            if let Ok(bstr) = range.GetText(128) {
                                if let Some(word) = clean_point_text(&bstr.to_string()) {
                                    return Some(word);
                                }
                            }
                        }
                    }
                }

                // Fallback: short control Name (e.g., button label, menu item, link text)
                if let Ok(name) = elem.CurrentName() {
                    if let Some(word) = clean_point_text(&name.to_string()) {
                        return Some(word);
                    }
                }
                None
            })();
            if should_uninit {
                CoUninitialize();
            }
            result
        }
    }

    static MOUSE_CFG: OnceLock<Mutex<GlobalShortcutsConfig>> = OnceLock::new();
    static MOUSE_APP: OnceLock<AppHandle> = OnceLock::new();

    unsafe fn current_modifiers_mask() -> u32 {
        let mut mask = 0u32;
        if (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 {
            mask |= MOD_CONTROL_FLAG;
        }
        if (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0 {
            mask |= MOD_ALT_FLAG;
        }
        if (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0 {
            mask |= MOD_SHIFT_FLAG;
        }
        mask
    }

    fn send_ctrl_c() {
        let key_ev = |vk: VIRTUAL_KEY, up: bool| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: if up {
                        KEYEVENTF_KEYUP
                    } else {
                        Default::default()
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        // Release Alt/Shift (including left/right variants) first so Windows receives clean Ctrl+C
        let inputs = [
            key_ev(VK_MENU, true),
            key_ev(VK_LMENU, true),
            key_ev(VK_RMENU, true),
            key_ev(VK_SHIFT, true),
            key_ev(VK_LSHIFT, true),
            key_ev(VK_RSHIFT, true),
            key_ev(VK_CONTROL, false),
            key_ev(VIRTUAL_KEY(0x43), false),
            key_ev(VIRTUAL_KEY(0x43), true),
            key_ev(VK_CONTROL, true),
        ];
        unsafe {
            let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }

    unsafe extern "system" fn low_level_mouse_proc(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code >= 0 {
            let msg = wparam.0 as u32;
            if msg == WM_LBUTTONUP || msg == WM_RBUTTONUP || msg == WM_MBUTTONUP {
                let swallow = SWALLOW_NEXT_UP_MSG.load(Ordering::SeqCst);
                if swallow == msg {
                    SWALLOW_NEXT_UP_MSG.store(0, Ordering::SeqCst);
                    return LRESULT(1);
                }
            }

            let btn = match msg {
                WM_LBUTTONDOWN => Some(("leftclick", WM_LBUTTONUP)),
                WM_RBUTTONDOWN => Some(("rightclick", WM_RBUTTONUP)),
                WM_MBUTTONDOWN => Some(("middleclick", WM_MBUTTONUP)),
                _ => None,
            };
            if let Some((btn_name, up_msg)) = btn {
                let ms = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                crate::typing::hook::reset_on_click(ms.pt.x, ms.pt.y);

                let mods = current_modifiers_mask();
                if mods != 0 {
                    let matched_id = MOUSE_CFG.get().and_then(|lock| {
                        let cfg = lock.lock().ok()?;
                        if !cfg.enabled {
                            return None;
                        }
                        let candidates = [
                            (ID_INSTANT_TRANSLATE, cfg.instant_translate.as_str()),
                            (ID_OCR_CAPTURE, cfg.ocr_capture.as_str()),
                            (ID_TOGGLE_WINDOW, cfg.toggle_window.as_str()),
                            (ID_TOGGLE_TYPING, cfg.toggle_typing.as_str()),
                        ];
                        for (id, spec) in candidates {
                            if let Some((cm, cb)) = parse_mouse_shortcut_canonical(spec) {
                                if cm == mods && cb == btn_name {
                                    return Some(id);
                                }
                            }
                        }
                        None
                    });

                    if let (Some(id), Some(app)) = (matched_id, MOUSE_APP.get()) {
                        // Swallow both down AND matching up so PDF viewers, browsers, and editors
                        // keep the selected text intact and never pop a context menu.
                        SWALLOW_NEXT_UP_MSG.store(up_msg, Ordering::SeqCst);
                        let app_c = app.clone();
                        std::thread::spawn(move || {
                            handle_hotkey_pressed(&app_c, id);
                        });
                        return LRESULT(1);
                    }
                }
            }
        }
        CallNextHookEx(None, code, wparam, lparam)
    }

    enum WorkerCmd {
        Apply(GlobalShortcutsConfig, mpsc::SyncSender<GlobalShortcutsStatus>),
    }

    struct HotkeyWorkerHandle {
        thread_id: u32,
        cmd_tx: mpsc::Sender<WorkerCmd>,
        join: Option<std::thread::JoinHandle<()>>,
    }

    static WORKER: OnceLock<Mutex<Option<HotkeyWorkerHandle>>> = OnceLock::new();
    static LAST_STATUS: OnceLock<Mutex<GlobalShortcutsStatus>> = OnceLock::new();

    fn register_single(id: i32, raw: &str, enabled: bool) -> ShortcutBindState {
        let trimmed = raw.trim().to_string();
        if !enabled || trimmed.is_empty() {
            return ShortcutBindState {
                shortcut: trimmed,
                active: false,
                error: None,
            };
        }
        match parse_shortcut_spec(&trimmed) {
            Ok(Some(parsed)) => {
                let res = unsafe {
                    RegisterHotKey(None, id, HOT_KEY_MODIFIERS(parsed.modifiers), parsed.vk)
                };
                match res {
                    Ok(()) => ShortcutBindState {
                        shortcut: trimmed,
                        active: true,
                        error: None,
                    },
                    Err(err) => ShortcutBindState {
                        shortcut: trimmed,
                        active: false,
                        error: Some(format!("Shortcut conflict or unavailable: {err}")),
                    },
                }
            }
            Ok(None) => {
                if is_mouse_shortcut(&trimmed) {
                    ShortcutBindState {
                        shortcut: trimmed,
                        active: true,
                        error: Some("مفعّل على مستوى النظام عبر WH_MOUSE_LL.".into()),
                    }
                } else {
                    ShortcutBindState {
                        shortcut: trimmed,
                        active: false,
                        error: None,
                    }
                }
            }
            Err(msg) => ShortcutBindState {
                shortcut: trimmed,
                active: false,
                error: Some(msg),
            },
        }
    }

    fn apply_on_thread(cfg: &GlobalShortcutsConfig) -> GlobalShortcutsStatus {
        unsafe {
            let _ = UnregisterHotKey(None, ID_INSTANT_TRANSLATE);
            let _ = UnregisterHotKey(None, ID_OCR_CAPTURE);
            let _ = UnregisterHotKey(None, ID_TOGGLE_WINDOW);
            let _ = UnregisterHotKey(None, ID_TOGGLE_TYPING);
        }

        let status = GlobalShortcutsStatus {
            enabled: cfg.enabled,
            instant_translate: register_single(
                ID_INSTANT_TRANSLATE,
                &cfg.instant_translate,
                cfg.enabled,
            ),
            ocr_capture: register_single(ID_OCR_CAPTURE, &cfg.ocr_capture, cfg.enabled),
            toggle_window: register_single(ID_TOGGLE_WINDOW, &cfg.toggle_window, cfg.enabled),
            toggle_typing: register_single(ID_TOGGLE_TYPING, &cfg.toggle_typing, cfg.enabled),
        };

        if let Some(lock) = MOUSE_CFG.get() {
            if let Ok(mut g) = lock.lock() {
                *g = cfg.clone();
            }
        }
        if let Some(lock) = LAST_STATUS.get() {
            if let Ok(mut g) = lock.lock() {
                *g = status.clone();
            }
        }
        status
    }

    fn handle_hotkey_pressed(app: &AppHandle, id: i32) {
        match id {
            ID_INSTANT_TRANSLATE => {
                let app_clone = app.clone();
                let click_pos = window_mgr::get_cursor_position();
                if CAPTURE_IN_FLIGHT
                    .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    std::thread::spawn(move || {
                        let _guard = InFlightGuard(&CAPTURE_IN_FLIGHT);
                        wait_for_trigger_release();
                        let seq_before = clipboard_seq();
                        send_ctrl_c();

                        let mut changed = false;
                        for _ in 0..14 {
                            std::thread::sleep(std::time::Duration::from_millis(15));
                            if clipboard_seq() != seq_before {
                                changed = true;
                                break;
                            }
                        }

                        // One retry for Chromium/WebView2 PDF iframes that lag on focus/copy
                        if !changed {
                            std::thread::sleep(std::time::Duration::from_millis(50));
                            send_ctrl_c();
                            for _ in 0..12 {
                                std::thread::sleep(std::time::Duration::from_millis(15));
                                if clipboard_seq() != seq_before {
                                    changed = true;
                                    break;
                                }
                            }
                        }

                        let mut text = if changed {
                            read_clipboard_unicode().unwrap_or_default()
                        } else {
                            String::new()
                        };

                        // No selection highlighted -> capture the word directly under the mouse cursor
                        // via UI Automation RangeFromPoint, falling back to cropped Windows.Media.Ocr.
                        if text.trim().is_empty() {
                            if let Some(w) = capture_word_at_point_uia(click_pos.x, click_pos.y)
                                .or_else(|| crate::ocr::ocr_word_at_point(click_pos.x, click_pos.y))
                            {
                                text = w;
                            }
                        }

                        // Only show the floating popup — never show or focus WIN_MAIN
                        window_mgr::show_translation_popup_at_cursor(
                            &app_clone,
                            Some(click_pos.x + 14),
                            Some(click_pos.y + 18),
                        );
                        if !text.trim().is_empty() {
                            let json_text =
                                serde_json::to_string(&text).unwrap_or_else(|_| "\"\"".into());
                            let app_eval = app_clone.clone();
                            let _ = app_clone.run_on_main_thread(move || {
                                if let Some(win) =
                                    app_eval.get_webview_window(window_mgr::WIN_TRANSLATION_POPUP)
                                {
                                    let _ = win.eval(&format!(
                                        "window.__hintTranslate && window.__hintTranslate({json_text});"
                                    ));
                                }
                            });
                            let _ = app_clone.emit(
                                "hint://instant-translate-text",
                                serde_json::json!({ "text": text }),
                            );
                        } else {
                            let app_eval = app_clone.clone();
                            let _ = app_clone.run_on_main_thread(move || {
                                if let Some(win) =
                                    app_eval.get_webview_window(window_mgr::WIN_TRANSLATION_POPUP)
                                {
                                    let _ = win.eval(
                                        "window.__hintTranslateNoSelection && window.__hintTranslateNoSelection();",
                                    );
                                }
                            });
                            let _ = app_clone.emit(
                                "hint://instant-translate-text",
                                serde_json::json!({ "text": "" }),
                            );
                        }
                    });
                }
                let _ = app.emit(
                    "hint://shortcut-triggered",
                    ShortcutActionEvent {
                        action: "instant_translate".into(),
                        value: "triggered".into(),
                    },
                );
            }
            ID_OCR_CAPTURE => {
                window_mgr::show_region_capture(app);
                let _ = app.emit(
                    "hint://shortcut-triggered",
                    ShortcutActionEvent {
                        action: "ocr_capture".into(),
                        value: "triggered".into(),
                    },
                );
            }
            ID_TOGGLE_WINDOW => {
                window_mgr::toggle_main_window(app);
                let _ = app.emit(
                    "hint://shortcut-triggered",
                    ShortcutActionEvent {
                        action: "toggle_window".into(),
                        value: "triggered".into(),
                    },
                );
            }
            ID_TOGGLE_TYPING => {
                if let Some(tray_state) = app.try_state::<crate::tray::TrayRuntimeState>() {
                    let next = !tray_state.is_typing_enabled();
                    tray_state.update_typing_enabled(next);
                    if let Some(state) = app.try_state::<crate::AppState>() {
                        let _ = state
                            .db
                            .set_setting("typing_enabled", if next { "true" } else { "false" });
                    }
                    let _ = app.emit("hint://typing-toggled", next);
                    let _ = app.emit(
                        "hint://shortcut-triggered",
                        ShortcutActionEvent {
                            action: "toggle_typing".into(),
                            value: if next { "enabled" } else { "disabled" }.into(),
                        },
                    );
                }
            }
            _ => {}
        }
    }

    pub fn spawn_worker(app: AppHandle, initial: GlobalShortcutsConfig) {
        let _ = LAST_STATUS.get_or_init(|| Mutex::new(GlobalShortcutsStatus::default()));
        let _ = MOUSE_CFG.get_or_init(|| Mutex::new(initial.clone()));
        let _ = MOUSE_APP.set(app.clone());
        let cell = WORKER.get_or_init(|| Mutex::new(None));
        if cell.lock().map(|g| g.is_some()).unwrap_or(false) {
            return;
        }

        let (cmd_tx, cmd_rx) = mpsc::channel::<WorkerCmd>();
        let (ready_tx, ready_rx) = mpsc::sync_channel::<u32>(1);

        let join_res = std::thread::Builder::new()
            .name("hint-global-hotkeys".into())
            .spawn(move || unsafe {
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let tid = GetCurrentThreadId();
                let mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), None, 0).ok();
                let _ = apply_on_thread(&initial);
                let _ = ready_tx.send(tid);

                loop {
                    let ret = GetMessageW(&mut msg, None, 0, 0);
                    if ret.0 <= 0 {
                        break;
                    }
                    if msg.message == WM_HOTKEY {
                        handle_hotkey_pressed(&app, msg.wParam.0 as i32);
                    } else if msg.message == WM_RELOAD_HOTKEYS {
                        while let Ok(WorkerCmd::Apply(next_cfg, reply)) = cmd_rx.try_recv() {
                            let status = apply_on_thread(&next_cfg);
                            let _ = reply.send(status);
                        }
                    }
                }

                if let Some(h) = mouse_hook {
                    let _ = UnhookWindowsHookEx(h);
                }

                let _ = UnregisterHotKey(None, ID_INSTANT_TRANSLATE);
                let _ = UnregisterHotKey(None, ID_OCR_CAPTURE);
                let _ = UnregisterHotKey(None, ID_TOGGLE_WINDOW);
                let _ = UnregisterHotKey(None, ID_TOGGLE_TYPING);
            });

        if let Ok(join_handle) = join_res {
            if let Ok(thread_id) = ready_rx.recv() {
                if let Ok(mut g) = cell.lock() {
                    *g = Some(HotkeyWorkerHandle {
                        thread_id,
                        cmd_tx,
                        join: Some(join_handle),
                    });
                }
            } else {
                let _ = join_handle.join();
            }
        }
    }

    pub fn apply(cfg: GlobalShortcutsConfig) -> Result<GlobalShortcutsStatus, String> {
        let Some(cell) = WORKER.get() else {
            return Err("Shortcut worker is not initialized".into());
        };
        let (cmd_tx, thread_id) = {
            let guard = cell
                .lock()
                .map_err(|e| format!("Worker lock poisoned: {e}"))?;
            let Some(ref handle) = *guard else {
                return Err("Shortcut worker handle unavailable".into());
            };
            (handle.cmd_tx.clone(), handle.thread_id)
        };
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        cmd_tx
            .send(WorkerCmd::Apply(cfg, reply_tx))
            .map_err(|e| format!("Failed sending shortcut config: {e}"))?;
        unsafe {
            let _ = PostThreadMessageW(thread_id, WM_RELOAD_HOTKEYS, WPARAM(0), LPARAM(0));
        }
        reply_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .map_err(|_| "Timed out waiting for shortcut registration".into())
    }

    pub fn current_status() -> GlobalShortcutsStatus {
        LAST_STATUS
            .get()
            .and_then(|l| l.lock().ok().map(|g| g.clone()))
            .unwrap_or_default()
    }

    pub fn shutdown() {
        let handle = WORKER.get().and_then(|cell| match cell.lock() {
            Ok(mut guard) => guard.take(),
            Err(p) => p.into_inner().take(),
        });
        if let Some(mut h) = handle {
            unsafe {
                let _ = PostThreadMessageW(h.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            if let Some(join) = h.join.take() {
                let _ = join.join();
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod win_hotkeys {
    use super::*;
    pub fn spawn_worker(_app: AppHandle, _initial: GlobalShortcutsConfig) {}
    pub fn apply(cfg: GlobalShortcutsConfig) -> Result<GlobalShortcutsStatus, String> {
        Ok(GlobalShortcutsStatus {
            enabled: cfg.enabled,
            ..Default::default()
        })
    }
    pub fn current_status() -> GlobalShortcutsStatus {
        GlobalShortcutsStatus::default()
    }
    pub fn shutdown() {}
}

pub use win_hotkeys::{apply, current_status, shutdown, spawn_worker};
