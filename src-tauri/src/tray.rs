use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;

use crate::{shortcuts, window_mgr};

pub static IS_QUITTING: AtomicBool = AtomicBool::new(false);

const INITIAL_TOOLTIP: &str = "Hint — المترجم الفوري ومساعد الكتابة الذكي";

#[derive(Clone, Debug, PartialEq, Eq)]
struct TrayMenuValues {
    locale: String,
    typing_enabled: bool,
    autostart_enabled: bool,
}

impl Default for TrayMenuValues {
    fn default() -> Self {
        Self {
            locale: "ar".to_string(),
            typing_enabled: true,
            autostart_enabled: false,
        }
    }
}

struct TrayHandles {
    open_item: MenuItem<Wry>,
    ocr_item: MenuItem<Wry>,
    typing_item: CheckMenuItem<Wry>,
    autostart_item: CheckMenuItem<Wry>,
    quit_item: MenuItem<Wry>,
}

thread_local! {
    static MAIN_TRAY_HANDLES: RefCell<Option<TrayHandles>> = const { RefCell::new(None) };
}

pub fn clear_main_thread_handles() {
    MAIN_TRAY_HANDLES.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() {
            *b = None;
        }
    });
}

#[derive(Default)]
struct TrayValuesState {
    app: Option<AppHandle>,
    desired: TrayMenuValues,
    applied: Option<TrayMenuValues>,
}

impl TrayValuesState {
    fn is_dirty(&self) -> bool {
        self.applied.as_ref() != Some(&self.desired)
    }
}

#[derive(Default)]
struct TrayRuntimeInner {
    values: Mutex<TrayValuesState>,
    update_queued: AtomicBool,
    autostart_gen: AtomicU64,
}

#[derive(Clone, Default)]
pub struct TrayRuntimeState {
    inner: Arc<TrayRuntimeInner>,
}

impl TrayRuntimeState {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock_values(&self) -> std::sync::MutexGuard<'_, TrayValuesState> {
        match self.inner.values.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        }
    }

    fn schedule_apply(&self, app_opt: Option<AppHandle>) {
        let Some(app) = app_opt else {
            return;
        };
        if self
            .inner
            .update_queued
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let state = self.clone();
        let app_for_closure = app.clone();
        if app
            .run_on_main_thread(move || {
                state.apply_pending_on_main_thread();
                let _ = app_for_closure;
            })
            .is_err()
        {
            self.inner.update_queued.store(false, Ordering::Release);
        }
    }

    fn apply_pending_on_main_thread(&self) {
        self.inner.update_queued.store(false, Ordering::Release);

        let (prev_applied, desired) = {
            let mut st = self.lock_values();
            if !st.is_dirty() {
                return;
            }
            let prev = st.applied.clone();
            let desired = st.desired.clone();
            st.applied = Some(desired.clone());
            (prev, desired)
        };

        MAIN_TRAY_HANDLES.with(|cell| {
            if let Ok(borrow) = cell.try_borrow() {
                if let Some(ref h) = *borrow {
                    apply_labels(h, prev_applied.as_ref(), &desired);
                }
            }
        });
    }

    pub fn clear_app_handle(&self) {
        self.lock_values().app = None;
    }

    pub fn update_locale(&self, locale: &str) {
        let (dirty, app_opt) = {
            let mut st = self.lock_values();
            st.desired.locale = locale.to_string();
            (st.is_dirty(), st.app.clone())
        };
        if dirty {
            self.schedule_apply(app_opt);
        }
    }

    pub fn update_typing_enabled(&self, enabled: bool) {
        let (dirty, app_opt) = {
            let mut st = self.lock_values();
            st.desired.typing_enabled = enabled;
            (st.is_dirty(), st.app.clone())
        };
        if dirty {
            self.schedule_apply(app_opt);
        }
    }

    pub fn is_typing_enabled(&self) -> bool {
        self.lock_values().desired.typing_enabled
    }

    pub fn set_autostart_cached(&self, enabled: bool) {
        self.inner.autostart_gen.fetch_add(1, Ordering::AcqRel);
        let (dirty, app_opt) = {
            let mut st = self.lock_values();
            if st.desired.autostart_enabled == enabled {
                return;
            }
            st.desired.autostart_enabled = enabled;
            (st.is_dirty(), st.app.clone())
        };
        if dirty {
            self.schedule_apply(app_opt);
        }
    }

    pub fn refresh_autostart_async(&self, app: &AppHandle) {
        let expected_gen = self.inner.autostart_gen.load(Ordering::Acquire);
        let state = self.clone();
        let app_clone = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let enabled = app_clone.autolaunch().is_enabled().unwrap_or(false);
            if state.inner.autostart_gen.load(Ordering::Acquire) == expected_gen {
                state.set_autostart_cached(enabled);
            }
        });
    }
}

fn apply_labels(h: &TrayHandles, prev: Option<&TrayMenuValues>, next: &TrayMenuValues) {
    let is_ar = next.locale != "en";
    let locale_changed = prev.map(|p| p.locale != next.locale).unwrap_or(true);
    let typing_changed = prev
        .map(|p| p.typing_enabled != next.typing_enabled)
        .unwrap_or(true);
    let autostart_changed = prev
        .map(|p| p.autostart_enabled != next.autostart_enabled)
        .unwrap_or(true);

    if locale_changed {
        let _ = h
            .open_item
            .set_text(if is_ar { "فتح Hint" } else { "Open Hint" });
        let _ = h.ocr_item.set_text(if is_ar {
            "التقاط نص من الشاشة (OCR)"
        } else {
            "OCR Screen Capture"
        });
        let _ = h.typing_item.set_text(if is_ar {
            "مساعد الكتابة الذكي"
        } else {
            "Toggle Typing Assistant"
        });
        let _ = h.autostart_item.set_text(if is_ar {
            "التشغيل التلقائي مع ويندوز"
        } else {
            "Autostart with Windows"
        });
        let _ = h
            .quit_item
            .set_text(if is_ar { "إنهاء Hint" } else { "Quit Hint" });
    }
    if typing_changed {
        let _ = h.typing_item.set_checked(next.typing_enabled);
    }
    if autostart_changed {
        let _ = h.autostart_item.set_checked(next.autostart_enabled);
    }
}

pub fn setup_tray(app: &tauri::App, tray_state: TrayRuntimeState) -> tauri::Result<()> {
    let initial = TrayMenuValues::default();

    let open_item = MenuItem::with_id(app, "open_hint", "فتح Hint", true, None::<&str>)?;
    let ocr_item = MenuItem::with_id(
        app,
        "ocr_capture",
        "التقاط نص من الشاشة (OCR)",
        true,
        None::<&str>,
    )?;
    let typing_item = CheckMenuItem::with_id(
        app,
        "toggle_typing",
        "مساعد الكتابة الذكي",
        true,
        initial.typing_enabled,
        None::<&str>,
    )?;
    let autostart_item = CheckMenuItem::with_id(
        app,
        "toggle_autostart",
        "التشغيل التلقائي مع ويندوز",
        true,
        false,
        None::<&str>,
    )?;
    let quit_item = MenuItem::with_id(app, "quit_app", "إنهاء Hint", true, None::<&str>)?;

    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;

    let menu = Menu::with_items(
        app,
        &[
            &open_item,
            &sep1,
            &ocr_item,
            &typing_item,
            &autostart_item,
            &sep2,
            &quit_item,
        ],
    )?;

    MAIN_TRAY_HANDLES.with(|cell| {
        if let Ok(mut b) = cell.try_borrow_mut() {
            *b = Some(TrayHandles {
                open_item,
                ocr_item,
                typing_item,
                autostart_item,
                quit_item,
            });
        }
    });

    {
        let mut st = tray_state.lock_values();
        st.app = Some(app.handle().clone());
        st.applied = Some(initial);
    }

    let tray_state_menu = tray_state.clone();
    let mut builder = TrayIconBuilder::with_id("main_tray")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip(INITIAL_TOOLTIP)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open_hint" => {
                window_mgr::show_main_window(app);
            }
            "ocr_capture" => {
                window_mgr::show_region_capture(app);
            }
            "toggle_typing" => {
                let next = !tray_state_menu.is_typing_enabled();
                tray_state_menu.update_typing_enabled(next);
                if let Some(state) = app.try_state::<crate::AppState>() {
                    let _ = state
                        .db
                        .set_setting("typing_enabled", if next { "true" } else { "false" });
                }
                let _ = app.emit("hint://typing-toggled", next);
            }
            "toggle_autostart" => {
                let app_handle = app.clone();
                let state_clone = tray_state_menu.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    let launcher = app_handle.autolaunch();
                    let currently_enabled = launcher.is_enabled().unwrap_or(false);
                    let res = if currently_enabled {
                        launcher.disable()
                    } else {
                        launcher.enable()
                    };
                    let current = launcher
                        .is_enabled()
                        .unwrap_or(if res.is_ok() { !currently_enabled } else { currently_enabled });
                    state_clone.set_autostart_cached(current);
                    let _ = app_handle.emit("hint://autostart-changed", current);
                });
            }
            "quit_app" => {
                IS_QUITTING.store(true, Ordering::SeqCst);
                let app_handle = app.clone();
                let state_clone = tray_state_menu.clone();
                window_mgr::hide_all_floating(app);
                let app_hide = app.clone();
                let _ = app.run_on_main_thread(move || {
                    if let Some(w) = app_hide.get_webview_window(window_mgr::WIN_MAIN) {
                        let _ = w.hide();
                    }
                });
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_millis(2000));
                    std::process::exit(0);
                });
                tauri::async_runtime::spawn_blocking(move || {
                    crate::translator::llama_engine::shutdown();
                    shortcuts::shutdown();
                    state_clone.clear_app_handle();
                    let app_exit = app_handle.clone();
                    let _ = app_handle.run_on_main_thread(move || {
                        clear_main_thread_handles();
                        let _ = app_exit.remove_tray_by_id("main_tray");
                        app_exit.exit(0);
                    });
                });
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                window_mgr::show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    tray_state.refresh_autostart_async(app.handle());
    Ok(())
}
