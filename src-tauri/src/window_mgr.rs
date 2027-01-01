use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition};

pub const WIN_MAIN: &str = "main";
pub const WIN_TRANSLATION_POPUP: &str = "translation-popup";
pub const WIN_SUGGESTION_BAR: &str = "suggestion-bar";
pub const WIN_REGION_CAPTURE: &str = "region-capture";

#[derive(Debug, Clone, Serialize)]
pub struct CursorPoint {
    pub x: i32,
    pub y: i32,
}

pub fn get_cursor_position() -> CursorPoint {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            return CursorPoint { x: pt.x, y: pt.y };
        }
    }
    CursorPoint { x: 400, y: 300 }
}

pub fn show_main_window(app: &AppHandle) {
    let app_c = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_c.get_webview_window(WIN_MAIN) {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
    });
}

pub fn toggle_main_window(app: &AppHandle) {
    let app_c = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_c.get_webview_window(WIN_MAIN) {
            let visible = win.is_visible().unwrap_or(false);
            let focused = win.is_focused().unwrap_or(false);
            if visible && focused {
                let _ = win.hide();
            } else {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
        }
    });
}

pub fn hide_window(app: &AppHandle, label: &str) {
    let app_c = app.clone();
    let label = label.to_string();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_c.get_webview_window(&label) {
            let _ = win.hide();
        }
    });
}

/// Shows the floating translation popup near the cursor with interactive controls working.
pub fn show_translation_popup_at_cursor(app: &AppHandle, x: Option<i32>, y: Option<i32>) {
    let cursor = get_cursor_position();
    let target_x = x.unwrap_or(cursor.x + 14);
    let target_y = y.unwrap_or(cursor.y + 18);

    let app_c = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_c.get_webview_window(WIN_TRANSLATION_POPUP) {
            let (clamped_x, clamped_y) = clamp_to_screen(target_x, target_y, 380, 260);
            let _ = win.set_position(PhysicalPosition::new(clamped_x, clamped_y));
            let _ = win.set_always_on_top(true);
            let _ = win.show();
            let _ = win.set_focus();
        }
    });
}

/// Shows the slim suggestion bar near the given screen coordinates WITHOUT stealing focus.
pub fn show_suggestion_bar(app: &AppHandle, x: Option<i32>, y: Option<i32>) {
    let cursor = get_cursor_position();
    let target_x = x.unwrap_or(cursor.x);
    let target_y = y.unwrap_or(cursor.y + 24);

    let app_c = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_c.get_webview_window(WIN_SUGGESTION_BAR) {
            let (clamped_x, clamped_y) = clamp_to_screen(target_x, target_y, 460, 56);
            let _ = win.set_position(PhysicalPosition::new(clamped_x, clamped_y));
            show_window_no_activate(&win);
        }
    });
}

pub fn show_region_capture(app: &AppHandle) {
    let app_c = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_c.get_webview_window(WIN_REGION_CAPTURE) {
            let _ = win.set_always_on_top(true);
            let _ = win.show();
            let _ = win.set_focus();
            let _ = app_c.emit("hint://region-capture-opened", true);
        }
    });
}

pub fn hide_all_floating(app: &AppHandle) {
    for label in [WIN_TRANSLATION_POPUP, WIN_SUGGESTION_BAR, WIN_REGION_CAPTURE] {
        hide_window(app, label);
    }
}

#[cfg(target_os = "windows")]
fn show_window_no_activate(win: &tauri::WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE,
        HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    if let Ok(raw_hwnd) = win.hwnd() {
        let hwnd = HWND(raw_hwnd.0);
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let desired = ex | (WS_EX_NOACTIVATE.0 as isize) | (WS_EX_TOOLWINDOW.0 as isize);
            if ex != desired {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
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
}

#[cfg(not(target_os = "windows"))]
fn show_window_no_activate(win: &tauri::WebviewWindow) {
    let _ = win.show();
}

#[cfg(target_os = "windows")]
fn clamp_to_screen(x: i32, y: i32, width: i32, height: i32) -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe {
        let sw = GetSystemMetrics(SM_CXSCREEN).max(width + 16);
        let sh = GetSystemMetrics(SM_CYSCREEN).max(height + 48);
        let cx = x.clamp(8, (sw - width - 8).max(8));
        let cy = y.clamp(8, (sh - height - 48).max(8));
        (cx, cy)
    }
}

#[cfg(not(target_os = "windows"))]
fn clamp_to_screen(x: i32, y: i32, _width: i32, _height: i32) -> (i32, i32) {
    (x.max(8), y.max(8))
}
