pub mod commands;
pub mod db;
pub mod dictionary;
pub mod documents;
pub mod models;
pub mod ocr;
pub mod shortcuts;
pub mod single_instance;
pub mod translator;
pub mod tray;
pub mod tts;
pub mod typing;
pub mod window_mgr;

#[cfg(test)]
mod stress_tests;

use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{Manager, WindowEvent};

pub struct AppState {
    pub db: Arc<db::Database>,
    pub tray: tray::TrayRuntimeState,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let minimize_requested = std::env::args().any(|a| a == "--minimized" || a == "--tray");
    let _instance_guard = match single_instance::acquire_or_activate(minimize_requested) {
        single_instance::SingleInstanceOutcome::Primary(guard) => guard,
        single_instance::SingleInstanceOutcome::ActivatedExisting => return,
    };

    let database = db::Database::open_default().expect("failed to initialize Hint SQLite database");
    let shortcuts_cfg = database.load_shortcuts_config();
    let tray_state = tray::TrayRuntimeState::new();
    let locale = database.get_setting("locale").unwrap_or_else(|| "ar".into());
    let typing_enabled = database
        .get_setting("typing_enabled")
        .map(|v| v != "false")
        .unwrap_or(true);
    tray_state.update_locale(&locale);
    tray_state.update_typing_enabled(typing_enabled);
    typing::hook::load_shortcuts_from_db(&database);

    let app_state = AppState {
        db: Arc::new(database),
        tray: tray_state.clone(),
    };

    let tray_setup = tray_state.clone();
    tauri::Builder::default()
        .manage(app_state)
        .manage(tray_state)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(move |app| {
            let _ = tray::setup_tray(app, tray_setup);
            single_instance::spawn_activation_listener(app.handle().clone());
            shortcuts::spawn_worker(app.handle().clone(), shortcuts_cfg);
            typing::hook::spawn_worker(app.handle().clone());

            if minimize_requested {
                if let Some(win) = app.get_webview_window(window_mgr::WIN_MAIN) {
                    let _ = win.hide();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == window_mgr::WIN_MAIN
                    && !tray::IS_QUITTING.load(Ordering::SeqCst)
                {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_status,
            commands::set_app_setting,
            commands::translate_text,
            commands::lookup_dictionary,
            commands::list_history,
            commands::toggle_history_favorite,
            commands::delete_history_item,
            commands::clear_history,
            commands::list_glossary,
            commands::upsert_glossary,
            commands::delete_glossary,
            commands::list_app_rules,
            commands::upsert_app_rule,
            commands::delete_app_rule,
            commands::list_keybindings,
            commands::update_keybinding,
            commands::reset_keybinding,
            commands::list_models,
            commands::set_active_model,
            commands::export_hintmodel,
            commands::import_hintmodel,
            commands::delete_model,
            commands::read_document_bytes,
            commands::extract_document,
            commands::translate_document,
            commands::translate_document_page,
            commands::export_document,
            commands::ocr_image_file,
            commands::ocr_screen_region,
            commands::tts_list_voices,
            commands::get_tts_capabilities,
            commands::tts_speak,
            commands::suggest_typing,
            commands::get_typing_diagnostics,
            commands::get_learned_typing_stats,
            commands::clear_learned_typing,
            commands::accept_typing_suggestion,
            commands::show_main_window,
            commands::show_translation_popup,
            commands::show_suggestion_bar,
            commands::show_region_capture,
            commands::hide_window,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Hint desktop application");
}
