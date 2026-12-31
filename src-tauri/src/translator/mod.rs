use regex::Regex;
use serde::{Deserialize, Serialize};
use std::time::Instant;

use crate::db::{Database, GlossaryEntry};
use crate::dictionary;
use crate::models;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslateRequest {
    pub text: String,
    pub source_lang: Option<String>, // "auto" | "ar" | "en"
    pub target_lang: Option<String>, // "ar" | "en"
    pub source_type: Option<String>, // "popup" | "pane" | "ocr" | "doc"
    pub tier_override: Option<String>,
    pub use_code_shield: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslateResponse {
    pub translated_text: String,
    pub source_lang: String,
    pub target_lang: String,
    pub tier_used: String,
    pub from_cache: bool,
    pub from_dictionary: bool,
    pub model_installed: bool,
    pub protected_tokens: usize,
    pub latency_ms: u64,
    pub notice: Option<String>,
}

pub fn detect_language(text: &str) -> &'static str {
    let mut ar_count = 0usize;
    let mut lat_count = 0usize;
    for ch in text.chars() {
        let code = ch as u32;
        if (0x0600..=0x06FF).contains(&code)
            || (0x0750..=0x077F).contains(&code)
            || (0x08A0..=0x08FF).contains(&code)
        {
            ar_count += 1;
        } else if ch.is_ascii_alphabetic() {
            lat_count += 1;
        }
    }
    if ar_count >= lat_count && ar_count > 0 {
        "ar"
    } else {
        "en"
    }
}

/// Smart Router selects fastest installed model for popup/short lookups,
/// or strongest installed model for paragraphs and documents.
pub fn select_tier(source_type: &str, text_len: usize, override_tier: Option<&str>) -> String {
    if let Some(t) = override_tier {
        if matches!(t, "mozilla" | "eco" | "balanced" | "pro" | "cloud") {
            return t.to_string();
        }
    }
    let models = models::list_models();
    let is_installed = |id: &str| models.iter().any(|m| m.id == id && m.installed);

    if source_type == "popup" || text_len < 120 {
        for cand in ["mozilla", "eco", "balanced", "pro"] {
            if is_installed(cand) {
                return cand.to_string();
            }
        }
    } else {
        for cand in ["pro", "balanced", "eco", "mozilla"] {
            if is_installed(cand) {
                return cand.to_string();
            }
        }
    }
    "none".to_string()
}

pub fn shield_code_and_urls(input: &str) -> (String, Vec<String>) {
    let mut tokens = Vec::new();
    let mut out = input.to_string();

    // Order matters: fenced blocks -> inline code -> URLs
    let patterns = [
        r"(?s)```.*?```",
        r"`[^`\r\n]+`",
        r"https?://[^\s\)\]>]+",
    ];

    for pat in patterns {
        if let Ok(re) = Regex::new(pat) {
            out = re
                .replace_all(&out, |caps: &regex::Captures<'_>| {
                    let idx = tokens.len();
                    tokens.push(caps[0].to_string());
                    format!("__HINT_SHIELD_{idx}__")
                })
                .into_owned();
        }
    }
    (out, tokens)
}

pub fn restore_shielded(input: &str, tokens: &[String]) -> String {
    let mut out = input.to_string();
    for (idx, tok) in tokens.iter().enumerate() {
        let placeholder = format!("__HINT_SHIELD_{idx}__");
        out = out.replace(&placeholder, tok);
    }
    out
}

pub fn apply_glossary(input: &str, glossary: &[GlossaryEntry]) -> String {
    let mut out = input.to_string();
    for item in glossary {
        if item.term.is_empty() || item.preferred_translation.is_empty() {
            continue;
        }
        if item.case_sensitive {
            out = out.replace(&item.term, &item.preferred_translation);
        } else {
            let escaped = regex::escape(&item.term);
            if let Ok(re) = Regex::new(&format!("(?i)\\b{escaped}\\b")) {
                out = re
                    .replace_all(&out, item.preferred_translation.as_str())
                    .into_owned();
            }
        }
    }
    out
}

pub fn translate_text(db: &Database, req: &TranslateRequest) -> Result<TranslateResponse, String> {
    let start = Instant::now();
    let raw_text = req.text.trim();
    if raw_text.is_empty() {
        return Ok(TranslateResponse {
            translated_text: String::new(),
            source_lang: "auto".into(),
            target_lang: req.target_lang.clone().unwrap_or_else(|| "ar".into()),
            tier_used: "none".into(),
            from_cache: false,
            from_dictionary: false,
            model_installed: false,
            protected_tokens: 0,
            latency_ms: 0,
            notice: None,
        });
    }

    let source_lang = match req.source_lang.as_deref() {
        Some("ar") => "ar".to_string(),
        Some("en") => "en".to_string(),
        _ => detect_language(raw_text).to_string(),
    };
    let target_lang = match req.target_lang.as_deref() {
        Some("ar") => "ar".to_string(),
        Some("en") => "en".to_string(),
        _ => {
            if source_lang == "ar" {
                "en".to_string()
            } else {
                "ar".to_string()
            }
        }
    };
    let source_type = req.source_type.as_deref().unwrap_or("pane");

    // 1. Instant SQLite cache lookup (< 2ms)
    if let Ok(Some(cached)) = db.lookup_cache(raw_text, &target_lang) {
        return Ok(TranslateResponse {
            translated_text: cached.translated_text,
            source_lang,
            target_lang,
            tier_used: "cache".into(),
            from_cache: true,
            from_dictionary: false,
            model_installed: true,
            protected_tokens: 0,
            latency_ms: start.elapsed().as_millis() as u64,
            notice: None,
        });
    }

    // 2. Code Shield protection
    let use_shield = req.use_code_shield.unwrap_or(true);
    let (shielded, tokens) = if use_shield {
        shield_code_and_urls(raw_text)
    } else {
        (raw_text.to_string(), Vec::new())
    };
    let protected_tokens = tokens.len();

    // 3. Dictionary / Acronym fast lookup for single words or short terms
    if !raw_text.contains('\n') && raw_text.split_whitespace().count() <= 3 {
        if let Ok(dict_res) = dictionary::lookup(db, raw_text, "all") {
            if let Some(first_group) = dict_res.exact_matches.first() {
                if let Some(entry) = first_group.entries.first() {
                    let translated = entry.ar_translation.clone();
                    let _ = db.insert_history(raw_text, &translated, &source_lang, &target_lang, source_type);
                    return Ok(TranslateResponse {
                        translated_text: translated,
                        source_lang,
                        target_lang,
                        tier_used: "dictionary".into(),
                        from_cache: false,
                        from_dictionary: true,
                        model_installed: true,
                        protected_tokens,
                        latency_ms: start.elapsed().as_millis() as u64,
                        notice: None,
                    });
                }
            }
            if let Some(acr_group) = dict_res.acronyms.first() {
                if let Some(acr) = acr_group.entries.first() {
                    if acr.acronym.eq_ignore_ascii_case(raw_text) {
                        let translated = format!("{} — {}", acr.full_form, acr.ar_meaning);
                        let _ = db.insert_history(raw_text, &translated, &source_lang, &target_lang, source_type);
                        return Ok(TranslateResponse {
                            translated_text: translated,
                            source_lang,
                            target_lang,
                            tier_used: "acronym".into(),
                            from_cache: false,
                            from_dictionary: true,
                            model_installed: true,
                            protected_tokens,
                            latency_ms: start.elapsed().as_millis() as u64,
                            notice: None,
                        });
                    }
                }
            }
        }
    }

    // 4. Custom Glossary application
    let glossary = db.list_glossary().unwrap_or_default();
    let glossary_applied = apply_glossary(&shielded, &glossary);

    // 5. Smart Router (no automatic model downloads!)
    let tier_used = select_tier(source_type, raw_text.len(), req.tier_override.as_deref());
    let model_installed = tier_used != "none";
    let restored = restore_shielded(&glossary_applied, &tokens);

    let notice = if !model_installed {
        Some("لا يوجد نموذج لغوي محمّل حالياً. تم تطبيق حماية الأكواد والمعجم الشخصي فقط — يمكنك استيراد حزمة .hintmodel من صفحة إدارة النماذج.".to_string())
    } else {
        Some(format!(
            "النموذج اللغوي '{tier_used}' جاهز على القرص — سيتم تفعيل الاستدلال المحلي عند ربط محرك ONNX/GGUF."
        ))
    };

    Ok(TranslateResponse {
        translated_text: restored,
        source_lang,
        target_lang,
        tier_used,
        from_cache: false,
        from_dictionary: false,
        model_installed,
        protected_tokens,
        latency_ms: start.elapsed().as_millis() as u64,
        notice,
    })
}
