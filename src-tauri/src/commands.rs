use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_autostart::ManagerExt;

use crate::db::{AppRuleEntry, GlossaryEntry, HistoryItem, KeybindingEntry};
use crate::dictionary::{self, DictionaryLookupResult};
use crate::documents::{self, DocumentPreview, DocumentSegment};
use crate::models::{self, ModelManifest, ModelTierInfo};
use crate::ocr::{self, OcrResult};
use crate::shortcuts::{self, GlobalShortcutsConfig, GlobalShortcutsStatus};
use crate::translator::{self, TranslateRequest, TranslateResponse};
use crate::tts::{self, TtsCapabilities, TtsSpeakResult, TtsVoiceInfo};
use crate::typing::{self, hook::TypingDiagnostics, SuggestionResult};
use crate::window_mgr;
use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStatusPayload {
    pub version: String,
    pub locale: String,
    pub typing_enabled: bool,
    pub word_segmentation: bool,
    pub code_aware_mode: String, // "auto_pause" | "code_keywords"
    pub smart_routing: bool,
    pub autostart_enabled: bool,
    pub active_model_tier: Option<String>,
    pub models_installed: usize,
    pub shortcuts_status: GlobalShortcutsStatus,
    pub typing_accept_key: String,
    pub typing_nav_mode: String,
}

#[tauri::command]
pub fn get_app_status(app: AppHandle, state: State<'_, AppState>) -> AppStatusPayload {
    let locale = state.db.get_setting("locale").unwrap_or_else(|| "ar".into());
    let typing_enabled = state
        .db
        .get_setting("typing_enabled")
        .map(|v| v != "false")
        .unwrap_or(true);
    let word_segmentation = state
        .db
        .get_setting("word_segmentation")
        .map(|v| v != "false")
        .unwrap_or(true);
    let code_aware_mode = state
        .db
        .get_setting("code_aware_mode")
        .unwrap_or_else(|| "auto_pause".into());
    let typing_accept_key = state
        .db
        .get_setting("typing_accept_key")
        .unwrap_or_else(|| "Tab".into());
    let typing_nav_mode = state
        .db
        .get_setting("typing_nav_mode")
        .unwrap_or_else(|| "Alt+Arrows".into());
    let manifest = models::load_manifest();
    let model_list = models::list_models();
    let models_installed = model_list.iter().filter(|m| m.installed).count();
    let autostart_enabled = app.autolaunch().is_enabled().unwrap_or(false);

    AppStatusPayload {
        version: env!("CARGO_PKG_VERSION").to_string(),
        locale,
        typing_enabled,
        word_segmentation,
        code_aware_mode,
        smart_routing: manifest.smart_routing,
        autostart_enabled,
        active_model_tier: manifest.active_tier,
        models_installed,
        shortcuts_status: shortcuts::current_status(),
        typing_accept_key,
        typing_nav_mode,
    }
}

#[tauri::command]
pub fn set_app_setting(
    app: AppHandle,
    state: State<'_, AppState>,
    key: String,
    value: String,
) -> Result<(), String> {
    state.db.set_setting(&key, &value)?;
    if key == "locale" {
        state.tray.update_locale(&value);
    } else if key == "typing_enabled" {
        state.tray.update_typing_enabled(value != "false");
    } else if key == "typing_accept_key" || key == "typing_nav_mode" {
        typing::hook::load_shortcuts_from_db(&state.db);
    } else if key == "smart_routing" {
        let mut m = models::load_manifest();
        m.smart_routing = value != "false";
        models::save_manifest(&m)?;
    } else if key == "autostart" {
        let launcher = app.autolaunch();
        if value == "true" {
            let _ = launcher.enable();
        } else {
            let _ = launcher.disable();
        }
        state.tray.set_autostart_cached(value == "true");
    }
    Ok(())
}

// --- Translation & Dictionary ---

#[tauri::command]
pub async fn translate_text(
    app: AppHandle,
    req: TranslateRequest,
) -> Result<TranslateResponse, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        translator::translate_text(&state.db, &req)
    })
    .await
    .map_err(|e| format!("Translation task failed: {e}"))?
}

#[tauri::command]
pub fn lookup_dictionary(
    state: State<'_, AppState>,
    query: String,
    filter: Option<String>,
) -> Result<DictionaryLookupResult, String> {
    dictionary::lookup(&state.db, &query, filter.as_deref().unwrap_or("all"))
}

// --- History & Favorites ---

#[tauri::command(rename_all = "snake_case")]
pub fn list_history(
    state: State<'_, AppState>,
    query: Option<String>,
    favorites_only: Option<bool>,
    source_type: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<HistoryItem>, String> {
    state.db.list_history(
        query.as_deref(),
        favorites_only.unwrap_or(false),
        source_type.as_deref(),
        limit.unwrap_or(100),
    )
}

#[tauri::command]
pub fn toggle_history_favorite(state: State<'_, AppState>, id: i64) -> Result<bool, String> {
    state.db.toggle_favorite(id)
}

#[tauri::command]
pub fn delete_history_item(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state.db.delete_history_item(id)
}

#[tauri::command(rename_all = "snake_case")]
pub fn clear_history(
    state: State<'_, AppState>,
    keep_favorites: Option<bool>,
    source_type: Option<String>,
) -> Result<(), String> {
    state
        .db
        .clear_history(keep_favorites.unwrap_or(false), source_type.as_deref())
}

// --- Custom Glossary ---

#[tauri::command]
pub fn list_glossary(state: State<'_, AppState>) -> Result<Vec<GlossaryEntry>, String> {
    state.db.list_glossary()
}

#[tauri::command(rename_all = "snake_case")]
pub fn upsert_glossary(
    state: State<'_, AppState>,
    term: String,
    preferred_translation: String,
    case_sensitive: Option<bool>,
) -> Result<GlossaryEntry, String> {
    state
        .db
        .upsert_glossary(&term, &preferred_translation, case_sensitive.unwrap_or(false))
}

#[tauri::command]
pub fn delete_glossary(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state.db.delete_glossary(id)
}

// --- App Rules ---

#[tauri::command]
pub fn list_app_rules(state: State<'_, AppState>) -> Result<Vec<AppRuleEntry>, String> {
    state.db.list_app_rules()
}

#[tauri::command(rename_all = "snake_case")]
pub fn upsert_app_rule(
    state: State<'_, AppState>,
    process_name: String,
    mode: String,
) -> Result<AppRuleEntry, String> {
    state.db.upsert_app_rule(&process_name, &mode)
}

#[tauri::command]
pub fn delete_app_rule(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state.db.delete_app_rule(id)
}

// --- Keybindings / Shortcuts ---

#[tauri::command]
pub fn list_keybindings(state: State<'_, AppState>) -> Result<Vec<KeybindingEntry>, String> {
    state.db.list_keybindings()
}

#[tauri::command(rename_all = "snake_case")]
pub fn update_keybinding(
    state: State<'_, AppState>,
    action_id: String,
    shortcut: String,
) -> Result<GlobalShortcutsStatus, String> {
    let mut cfg = state.db.load_shortcuts_config();
    match action_id.as_str() {
        "instant_translate" => cfg.instant_translate = shortcut.clone(),
        "ocr_capture" => cfg.ocr_capture = shortcut.clone(),
        "toggle_window" => cfg.toggle_window = shortcut.clone(),
        "toggle_typing" => cfg.toggle_typing = shortcut.clone(),
        _ => return Err(format!("Unknown shortcut action: {action_id}")),
    }
    let conflicts = shortcuts::detect_conflicts(&cfg);
    if !conflicts.is_empty() {
        return Err(format!("Shortcut conflict detected: {}", conflicts.join(", ")));
    }
    state.db.set_keybinding(&action_id, &shortcut)?;
    shortcuts::apply(cfg)
}

#[tauri::command(rename_all = "snake_case")]
pub fn reset_keybinding(
    state: State<'_, AppState>,
    action_id: Option<String>,
) -> Result<GlobalShortcutsStatus, String> {
    state.db.reset_keybinding(action_id.as_deref())?;
    let cfg: GlobalShortcutsConfig = state.db.load_shortcuts_config();
    shortcuts::apply(cfg)
}

// --- Models (.hintmodel import/export, NO downloads) ---

#[tauri::command]
pub fn list_models() -> Vec<ModelTierInfo> {
    models::list_models()
}

#[tauri::command(rename_all = "snake_case")]
pub fn set_active_model(tier_id: Option<String>) -> Result<ModelManifest, String> {
    models::set_active_tier(tier_id)
}

#[tauri::command(rename_all = "snake_case")]
pub fn export_hintmodel(tier_id: String, dest_path: String) -> Result<String, String> {
    models::export_hintmodel(&tier_id, &dest_path)
}

#[tauri::command(rename_all = "snake_case")]
pub fn import_hintmodel(src_path: String) -> Result<ModelTierInfo, String> {
    models::import_hintmodel(&src_path)
}

#[tauri::command(rename_all = "snake_case")]
pub fn delete_model(tier_id: String) -> Result<(), String> {
    models::delete_model(&tier_id)
}

// --- Documents ---

#[tauri::command]
pub fn read_document_bytes(path: String) -> Result<Vec<u8>, String> {
    let p = std::path::Path::new(&path);
    if !p.is_file() {
        return Err(format!("File not found: {path}"));
    }
    let ext = p
        .extension()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "pdf" | "docx" | "pptx" | "txt" | "md") {
        return Err(format!("Unsupported file type: .{ext}"));
    }
    let meta = std::fs::metadata(p).map_err(|e| format!("Failed reading file metadata: {e}"))?;
    if meta.len() > 100 * 1024 * 1024 {
        return Err("File exceeds 100 MB preview limit".into());
    }
    std::fs::read(p).map_err(|e| format!("Failed reading file bytes: {e}"))
}

#[tauri::command]
pub async fn extract_document(path: String) -> Result<DocumentPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            documents::extract_document_segments(&path)
        }))
        .unwrap_or_else(|_| Err("Unexpected panic while extracting document".into()))
    })
    .await
    .map_err(|e| format!("Document extraction task failed: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
pub async fn translate_document(
    app: AppHandle,
    path: String,
    target_lang: String,
) -> Result<DocumentPreview, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        documents::translate_document(&state.db, &path, &target_lang)
    })
    .await
    .map_err(|e| format!("Document translation task failed: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
pub async fn translate_document_page(
    app: AppHandle,
    segment: DocumentSegment,
    target_lang: String,
) -> Result<DocumentSegment, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        documents::translate_document_page(&state.db, segment, &target_lang)
    })
    .await
    .map_err(|e| format!("Page translation task failed: {e}"))?
}

#[tauri::command(rename_all = "snake_case")]
pub fn export_document(
    segments: Vec<DocumentSegment>,
    dest_path: String,
    mode: String,
    format: String,
    font_family_ar: Option<String>,
    font_family_en: Option<String>,
    font_scale_pct: Option<f32>,
) -> Result<String, String> {
    documents::export_document(
        &segments,
        &dest_path,
        &mode,
        &format,
        font_family_ar.as_deref(),
        font_family_en.as_deref(),
        font_scale_pct,
    )
}

// --- OCR & TTS ---

#[tauri::command]
pub fn ocr_image_file(path: String) -> Result<OcrResult, String> {
    ocr::ocr_image_file(&path)
}

#[tauri::command]
pub fn ocr_screen_region(x: i32, y: i32, width: i32, height: i32) -> Result<OcrResult, String> {
    ocr::ocr_screen_region(x, y, width, height)
}

#[tauri::command]
pub fn tts_list_voices() -> Vec<TtsVoiceInfo> {
    tts::list_voices()
}

#[tauri::command]
pub fn get_tts_capabilities() -> TtsCapabilities {
    tts::get_capabilities()
}

#[tauri::command]
pub async fn tts_speak(text: String, lang: Option<String>) -> TtsSpeakResult {
    tauri::async_runtime::spawn_blocking(move || tts::speak_text(&text, lang.as_deref()))
        .await
        .unwrap_or_else(|e| TtsSpeakResult {
            spoken: false,
            voice_used: None,
            bytes_synthesized: 0,
            engine: "none".into(),
            audio_base64: None,
            error: Some(format!("TTS task failed: {e}")),
        })
}

// --- Typing Assistant ---

#[tauri::command(rename_all = "snake_case")]
pub fn suggest_typing(
    state: State<'_, AppState>,
    input: String,
    app_name: Option<String>,
) -> SuggestionResult {
    typing::suggest_completions(&state.db, &input, app_name.as_deref())
}

#[tauri::command]
pub fn get_typing_diagnostics() -> TypingDiagnostics {
    typing::hook::diagnostics()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LearnedTypingStats {
    pub words: usize,
    pub pairs: usize,
}

#[tauri::command]
pub fn get_learned_typing_stats(state: State<'_, AppState>) -> LearnedTypingStats {
    let (words, pairs) = state.db.learned_typing_stats();
    LearnedTypingStats { words, pairs }
}

#[tauri::command]
pub fn clear_learned_typing(state: State<'_, AppState>) -> Result<(), String> {
    state.db.clear_learned_typing()
}

#[tauri::command]
pub fn accept_typing_suggestion(app: AppHandle, text: Option<String>) {
    typing::hook::accept_suggestion(&app, text.as_deref());
}

// --- Floating Window Controls ---

#[tauri::command]
pub fn show_main_window(app: AppHandle) {
    window_mgr::show_main_window(&app);
}

#[tauri::command]
pub fn show_translation_popup(app: AppHandle, x: Option<i32>, y: Option<i32>) {
    window_mgr::show_translation_popup_at_cursor(&app, x, y);
}

#[tauri::command]
pub fn show_suggestion_bar(app: AppHandle, x: Option<i32>, y: Option<i32>) {
    window_mgr::show_suggestion_bar(&app, x, y);
}

#[tauri::command]
pub fn show_region_capture(app: AppHandle) {
    window_mgr::show_region_capture(&app);
}

#[tauri::command]
pub fn hide_window(app: AppHandle, label: String) {
    window_mgr::hide_window(&app, &label);
}
