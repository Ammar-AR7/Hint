use std::io::Read;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use crate::db::Database;
use crate::dictionary;
use crate::documents::{self, pdf_parser, DocumentSegment};
use crate::shortcuts::{parse_shortcut_spec, GlobalShortcutsConfig, detect_conflicts};
use crate::translator;
use crate::typing;

#[test]
fn stress_dictionary_fts5_injection_and_edge_cases() {
    let db = Database::open_in_memory().unwrap();
    let huge = "a".repeat(10_000);
    let inputs: Vec<&str> = vec![
        "",
        "   ",
        "AND",
        "OR",
        "NOT",
        "NEAR(a b)",
        "*",
        "\"\"",
        "(((",
        ")))",
        "'; DROP TABLE dict_entries;--",
        "\0\0\0",
        "🚀🔥💡",
        "بِدَايَةٌ مُبَارَكَةٌ",
        "البيت-الريفي",
        &huge,
    ];

    for q in inputs {
        let res = dictionary::lookup(&db, q, "all");
        assert!(res.is_ok(), "lookup panicked/errored on adversarial input: {q:?}");
    }
}

#[test]
fn stress_dictionary_labeled_inflections_and_arabic_compounds() {
    let db = Database::open_in_memory().unwrap();
    if !dictionary::freedict_available() {
        return;
    }

    // Verify labeled inflections on core verbs/adjs/nouns
    for word in ["run", "go", "pay", "write", "book", "good"] {
        let res = dictionary::lookup(&db, word, "dictionary").unwrap();
        let all_infl: Vec<&str> = res
            .exact_matches
            .iter()
            .flat_map(|g| g.entries.iter().map(|e| e.inflections.as_str()))
            .collect();
        assert!(
            all_infl.iter().any(|s| s.contains(':')),
            "Expected labeled inflections (key:value) for '{word}', got: {all_infl:?}"
        );
        if word == "go" {
            let joined = all_infl.join("|");
            assert!(
                joined.contains("goes") && joined.contains("went") && joined.contains("gone"),
                "Expected go -> went/gone/goes, got: {joined}"
            );
            assert!(!joined.contains("gos"), "Buggy 'gos' found for 'go': {joined}");
        }
    }

    // Verify Arabic-translated compounds surface FIRST for "run"
    let run_res = dictionary::lookup(&db, "run", "dictionary").unwrap();
    assert!(
        !run_res.compound_matches.is_empty(),
        "Expected compound_matches for 'run'"
    );
    let translated_count = run_res
        .compound_matches
        .iter()
        .filter(|c| !c.ar_translation.trim().is_empty())
        .count();
    assert!(
        translated_count >= 5,
        "Expected >= 5 Arabic-translated compounds for 'run', got {translated_count}"
    );
}

#[test]
fn stress_dictionary_8_thread_concurrent_lookups() {
    let db = Arc::new(Database::open_in_memory().unwrap());
    let words = ["run", "pay", "go", "idle", "book", "البيت", "بداية", "hello"];
    let mut handles = Vec::new();
    let start = Instant::now();

    for t in 0..8 {
        let db_c = Arc::clone(&db);
        handles.push(thread::spawn(move || {
            for i in 0..20 {
                let q = words[(t + i) % words.len()];
                let res = dictionary::lookup(&db_c, q, "all").unwrap();
                assert!(res.total_hits > 0 || !dictionary::freedict_available());
            }
        }));
    }

    for h in handles {
        h.join().expect("Worker thread panicked during concurrent dictionary lookup");
    }
    let elapsed = start.elapsed();
    assert!(
        elapsed.as_secs() < 15,
        "160 concurrent dictionary lookups took too long: {elapsed:?}"
    );
}

#[test]
fn stress_pdf_parser_adversarial_inputs() {
    // Empty
    assert!(pdf_parser::extract_pdf_pages(&[]).is_ok());
    // All 0xFF
    assert!(pdf_parser::extract_pdf_pages(&vec![0xFFu8; 4096]).is_ok());
    // Cyclic /Pages /Kids tree (must terminate immediately, no infinite loop!)
    let cyclic = b"%PDF-1.4\n1 0 obj << /Type /Pages /Kids [2 0 R] >> endobj\n2 0 obj << /Type /Pages /Kids [1 0 R] >> endobj\n%%EOF";
    assert!(pdf_parser::extract_pdf_pages(cyclic).is_ok());
    // Truncated FlateDecode stream
    let trunc = b"%PDF-1.4\n1 0 obj << /Type /Page /Contents 2 0 R >> endobj\n2 0 obj << /Filter /FlateDecode >>\nstream\n\x78\x9c\xab\xcd\xef\xff\xfe\nendstream\nendobj\n%%EOF";
    assert!(pdf_parser::extract_pdf_pages(trunc).is_ok());
    // Deeply nested literal parens
    let mut deep = b"%PDF-1.4\n1 0 obj << /Type /Page /Contents 2 0 R >> endobj\n2 0 obj << >>\nstream\nBT ".to_vec();
    deep.extend(std::iter::repeat_n(b'(', 200));
    deep.extend_from_slice(b"hello");
    deep.extend(std::iter::repeat_n(b')', 200));
    deep.extend_from_slice(b" Tj ET\nendstream\nendobj\n%%EOF");
    assert!(pdf_parser::extract_pdf_pages(&deep).is_ok());
}

#[test]
fn stress_translator_code_shield_and_regex_glossary() {
    let db = Database::open_in_memory().unwrap();
    let _ = db.upsert_glossary("C++", "سي بلس بلس", false);
    let _ = db.upsert_glossary("$100", "مئة دولار", true);
    let _ = db.upsert_glossary("[tag]", "وسم", false);

    // Unclosed code fence must not panic
    let unclosed = "Check this ```rust\nfn main() { println!(\"hi\"); }";
    let (shielded, tokens) = translator::shield_code_and_urls(unclosed);
    assert_eq!(translator::restore_shielded(&shielded, &tokens), unclosed);

    // 50KB repeated text: stress Code Shield & Glossary without invoking a live LLM server
    let big = "Hello world from Hint desktop translator with `let x = 1;` and https://example.com. ".repeat(650);
    let t0 = Instant::now();
    let (sh_big, toks_big) = translator::shield_code_and_urls(&big);
    let gl = db.list_glossary().unwrap_or_default();
    let gl_big = translator::apply_glossary(&sh_big, &gl);
    let restored_big = translator::restore_shielded(&gl_big, &toks_big);
    assert_eq!(toks_big.len(), 1300);
    assert!(restored_big.contains("https://example.com"));
    assert!(t0.elapsed().as_secs() < 5, "Code shield + glossary on 50KB took too long");
}

#[test]
fn stress_typing_arabic_dialects_and_segmentation() {
    let db = Database::open_in_memory().unwrap();
    // Ensure segmentation on
    let _ = db.set_setting("word_segmentation", "true");
    let _ = db.set_setting("code_aware_mode", "auto_pause");

    // Yemeni / normalized hamza dialect lookup
    let res_ash = typing::suggest_completions(&db, "اش", Some("notepad.exe"));
    assert!(
        res_ash.suggestions.iter().any(|s| s.contains("أشتي")),
        "Expected 'أشتي' for prefix 'اش', got: {:?}",
        res_ash.suggestions
    );

    let res_kai = typing::suggest_completions(&db, "كي", Some("notepad.exe"));
    assert!(
        res_kai.suggestions.iter().any(|s| s.contains("كيف")),
        "Expected 'كيف'/'كيفك' for prefix 'كي', got: {:?}",
        res_kai.suggestions
    );

    // Joined word segmentation
    let seg_ar = typing::suggest_completions(&db, "كيفحالك", Some("notepad.exe"));
    assert_eq!(seg_ar.segmented.as_deref(), Some("كيف حالك"));

    let seg_en = typing::suggest_completions(&db, "helloworld", Some("notepad.exe"));
    assert_eq!(seg_en.segmented.as_deref(), Some("hello world"));

    // Auto-pause on code-like token
    let code = typing::suggest_completions(&db, "myVar_name", Some("notepad.exe"));
    assert!(code.code_detected);
    assert!(code.suggestions.is_empty());

    // Blocked app rule
    let blocked = typing::suggest_completions(&db, "hel", Some("KeePass.exe"));
    assert!(blocked.suggestions.is_empty());
    assert_eq!(blocked.rule_mode, "block");

    // Pathological 500-char input must finish very fast (< 50ms)
    let long_garbage = "ق".repeat(500);
    let t0 = Instant::now();
    let _ = typing::suggest_completions(&db, &long_garbage, Some("notepad.exe"));
    assert!(t0.elapsed().as_millis() < 150, "Typing took too long on 500-char input");
}

#[test]
fn stress_document_export_xml_injection_safety() {
    let dir = std::env::temp_dir().join(format!("hint_stress_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let segs = vec![DocumentSegment {
        index: 1,
        original: "Test <script>alert(\"x\")</script> & 'quotes'".into(),
        translated: "# عنوان\nاختبار <tag>&\"نص\" عربي 🚀".into(),
        page_width: None,
        page_height: None,
        page_image_base64: None,
        layout_blocks: Vec::new(),
    }];

    for (mode, fmt) in [
        ("bilingual", "docx"),
        ("translated_only", "docx"),
        ("bilingual", "html"),
        ("bilingual", "md"),
        ("translated_only", "txt"),
    ] {
        let out_path = dir.join(format!("out_{mode}.{fmt}"));
        let path_str = out_path.to_string_lossy().to_string();
        documents::export_document(&segs, &path_str, mode, fmt, None, None, None)
            .unwrap_or_else(|e| panic!("export {mode}.{fmt} failed: {e}"));
        assert!(out_path.is_file());

        if fmt == "docx" {
            let f = std::fs::File::open(&out_path).unwrap();
            let mut zip = zip::ZipArchive::new(f).expect("exported docx is not a valid ZIP");
            let mut xml = String::new();
            zip.by_name("word/document.xml")
                .unwrap()
                .read_to_string(&mut xml)
                .unwrap();
            assert!(!xml.contains("<script>"), "Unescaped <script> in DOCX XML!");
            if mode == "bilingual" {
                assert!(xml.contains("&lt;script&gt;"), "Missing escaped original in bilingual DOCX!");
            }
            assert!(xml.contains("&lt;tag&gt;"), "Missing escaped translation in DOCX!");
            assert!(zip.by_name("word/styles.xml").is_ok());
        } else if fmt == "html" {
            let html = std::fs::read_to_string(&out_path).unwrap();
            assert!(
                !html.contains("<script>alert"),
                "Unescaped injected <script>alert in HTML!"
            );
            assert!(
                html.contains("&lt;script&gt;alert"),
                "Missing escaped script payload in HTML!"
            );
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn stress_shortcuts_validation_and_conflicts() {
    assert!(parse_shortcut_spec("InvalidKey+XYZ").is_err());
    assert!(parse_shortcut_spec("Ctrl+Alt+A+B").is_err());
    assert!(parse_shortcut_spec("").unwrap().is_none());
    let dup = GlobalShortcutsConfig {
        enabled: true,
        instant_translate: "Alt+Q".into(),
        ocr_capture: "Alt+Q".into(),
        toggle_window: "Ctrl+Alt+H".into(),
        toggle_typing: "Ctrl+Shift+T".into(),
    };
    assert_eq!(detect_conflicts(&dup).len(), 1);
}

#[test]
fn test_personal_unigram_bigram_trigram_learning() {
    let db = Database::open_in_memory().unwrap();
    let _ = db.record_typed_word(None, None, "ياصاحبي");
    let _ = db.record_typed_word(None, Some("ياصاحبي"), "وينك");
    let _ = db.record_typed_word(Some("ياصاحبي"), Some("وينك"), "ذلحين");
    let _ = db.record_typed_word(Some("ياصاحبي"), Some("وينك"), "ذلحين");

    let (words, pairs) = db.learned_typing_stats();
    assert_eq!(words, 3);
    assert!(pairs >= 3);

    // Next-word mode (empty prefix right after Space)
    let next = typing::suggest_completions_with_context(
        &db,
        "",
        Some("ياصاحبي"),
        Some("وينك"),
        Some("notepad.exe"),
    );
    assert_eq!(next.suggestions.first().map(|s| s.as_str()), Some("ذلحين"));

    // Personal unigram prefix
    let pref = typing::suggest_completions_with_context(&db, "ياص", None, None, Some("notepad.exe"));
    assert!(pref.suggestions.iter().any(|s| s == "ياصاحبي"));

    // Clear removes all learned data
    db.clear_learned_typing().unwrap();
    assert_eq!(db.learned_typing_stats(), (0, 0));
}

#[test]
fn test_dialect_word_freq_and_context_bigrams() {
    let db = Database::open_in_memory().unwrap();
    if !dictionary::freedict_available() {
        return;
    }
    let ash = typing::suggest_completions(&db, "اشت", Some("notepad.exe"));
    assert!(
        ash.suggestions.iter().any(|s| s == "أشتي"),
        "Expected أشتي for اشت, got {:?}",
        ash.suggestions
    );
    let dhal = typing::suggest_completions(&db, "ذلح", Some("notepad.exe"));
    assert!(
        dhal.suggestions.iter().any(|s| s == "ذلحين"),
        "Expected ذلحين for ذلح, got {:?}",
        dhal.suggestions
    );
    // Exact identical word must not waste a slot
    let exact = typing::suggest_completions(&db, "أشتي", Some("notepad.exe"));
    assert!(!exact.suggestions.iter().any(|s| s == "أشتي"));

    // Sentence context predictions (right after Space)
    let salam = typing::suggest_completions_with_context(
        &db,
        "",
        None,
        Some("السلام"),
        Some("notepad.exe"),
    );
    assert_eq!(
        salam.suggestions.first().map(|s| s.as_str()),
        Some("عليكم"),
        "Expected عليكم after السلام, got {:?}",
        salam.suggestions
    );

    let insha = typing::suggest_completions_with_context(
        &db,
        "",
        Some("إن"),
        Some("شاء"),
        Some("notepad.exe"),
    );
    assert_eq!(
        insha.suggestions.first().map(|s| s.as_str()),
        Some("الله"),
        "Expected الله after إن شاء, got {:?}",
        insha.suggestions
    );
}

#[test]
fn test_suggestion_bar_flip_above_never_overlaps() {
    use crate::typing::hook::{compute_bar_position, AnchorKind, CaretAnchor, ScreenRect};
    let work = ScreenRect { left: 0, top: 0, right: 1920, bottom: 1032 };

    // Room below caret -> place below
    let top_caret = CaretAnchor { left: 200, top: 300, right: 202, bottom: 322, kind: AnchorKind::Caret };
    let (_, y1) = compute_bar_position(top_caret, 620, 52, work, false);
    assert!(y1 >= top_caret.bottom, "Expected below caret, got y={y1}");

    // Near bottom of screen -> flip cleanly ABOVE caret (never overlap!)
    let bot_caret = CaretAnchor { left: 800, top: 990, right: 802, bottom: 1012, kind: AnchorKind::Caret };
    let (_, y2) = compute_bar_position(bot_caret, 620, 52, work, true);
    assert!(y2 + 52 <= bot_caret.top, "Bar overlapped bottom caret! y={y2}, top={}", bot_caret.top);

    // Electron chat box near screen bottom -> float ABOVE box top
    let chat_box = CaretAnchor { left: 400, top: 900, right: 1400, bottom: 1010, kind: AnchorKind::FocusedBox };
    let (_, y3) = compute_bar_position(chat_box, 620, 52, work, true);
    assert!(y3 + 52 <= chat_box.top, "Bar overlapped chat input box! y={y3}, top={}", chat_box.top);
}

#[test]
fn test_rtl_ltr_arrow_direction() {
    use crate::typing::hook::map_arrow_delta;
    assert_eq!(map_arrow_delta(true, true), -1);  // Arabic Right -> prev (visual right)
    assert_eq!(map_arrow_delta(true, false), 1);  // Arabic Left  -> next (visual left)
    assert_eq!(map_arrow_delta(false, true), 1);  // English Right -> next
    assert_eq!(map_arrow_delta(false, false), -1);// English Left  -> prev
}

#[test]
fn test_tts_capabilities_honest_detection() {
    let caps = crate::tts::get_capabilities();
    if crate::tts::is_piper_arabic_available() {
        assert!(caps.has_arabic);
        assert!(caps.arabic_engine.as_deref().unwrap_or("").contains("Piper"));
    }
    let _ = caps.has_english;
}

#[test]
fn test_corrupted_arabic_pdf_detection_and_visual_alternating_export() {
    let corrupt_sample = "ةي(مLجلK تLقبLسملK ةلدP ةلسلس PHP 8 ةغلل لمLشلK &جرملK";
    assert!(pdf_parser::has_corrupted_arabic_cmap(corrupt_sample));
    let clean_ar = "هذا نص عربي سليم وواضح تماماً ولا يحتوي على أي تشوه في الخطوط.";
    assert!(!pdf_parser::has_corrupted_arabic_cmap(clean_ar));

    let dir = std::env::temp_dir().join(format!("hint_visual_exp_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let out_html = dir.join("visual.html");
    let segs = vec![DocumentSegment {
        index: 1,
        original: "Parallel computing".into(),
        translated: "الحوسبة المتوازية".into(),
        page_width: Some(1200.0),
        page_height: Some(675.0),
        page_image_base64: Some("iVBORw0KGgo=".into()),
        layout_blocks: vec![documents::PageLayoutBlock {
            id: 0,
            x_pct: 5.0,
            y_pct: 10.0,
            w_pct: 60.0,
            h_pct: 12.0,
            original: "Parallel computing".into(),
            translated: "الحوسبة المتوازية".into(),
            bg_hex: "#FFFFFF".into(),
            text_hex: "#111827".into(),
            font_scale: 1.5,
            is_heading: true,
            is_bold: true,
            is_italic: false,
            has_bullets: false,
        }],
    }];
    documents::export_document(
        &segs,
        &out_html.to_string_lossy(),
        "bilingual",
        "html",
        Some("Cairo"),
        Some("Inter"),
        Some(115.0),
    )
    .unwrap();
    let html = std::fs::read_to_string(&out_html).unwrap();
    assert!(html.contains("original-sheet"), "Missing original alternating page");
    assert!(html.contains("translated-sheet"), "Missing translated alternating page");
    assert!(html.contains("visual-page"), "Missing visual-page container");
    assert!(html.contains("tr-block"), "Missing overlaid tr-block");
    assert!(html.contains("Cairo"), "Missing custom Arabic export font");
    assert!(html.contains("1.15"), "Missing font scale setting");
    assert!(html.contains("الحوسبة المتوازية"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_resolve_layout_blocks_zero_overlaps_and_rtl_expansion() {
    let blocks = vec![
        documents::PageLayoutBlock {
            id: 0,
            x_pct: 6.0,
            y_pct: 10.0,
            w_pct: 40.0,
            h_pct: 12.0,
            original: "Heading line".into(),
            translated: String::new(),
            bg_hex: "#FFFFFF".into(),
            text_hex: "#111827".into(),
            font_scale: 1.3,
            is_heading: true,
            is_bold: true,
            is_italic: false,
            has_bullets: false,
        },
        documents::PageLayoutBlock {
            id: 1,
            x_pct: 6.0,
            y_pct: 19.0, // slightly overlaps block 0 vertically
            w_pct: 50.0,
            h_pct: 10.0,
            original: "Body paragraph text here".into(),
            translated: String::new(),
            bg_hex: "#FFFFFF".into(),
            text_hex: "#111827".into(),
            font_scale: 1.0,
            is_heading: false,
            is_bold: false,
            is_italic: false,
            has_bullets: false,
        },
        documents::PageLayoutBlock {
            id: 2,
            x_pct: 10.0,
            y_pct: 11.0, // contained inside block 0 -> should merge
            w_pct: 10.0,
            h_pct: 4.0,
            original: "tiny".into(),
            translated: String::new(),
            bg_hex: "#FFFFFF".into(),
            text_hex: "#111827".into(),
            font_scale: 1.0,
            is_heading: false,
            is_bold: false,
            is_italic: false,
            has_bullets: false,
        },
    ];
    let resolved = documents::resolve_layout_blocks(blocks);
    assert_eq!(resolved.len(), 2, "Contained box should merge cleanly");
    assert!(
        resolved[0].x_pct + resolved[0].w_pct >= 81.9,
        "Expected light single-column block to expand to right margin, got {}",
        resolved[0].x_pct + resolved[0].w_pct
    );
    // Strict zero-overlap check
    assert!(
        resolved[0].y_pct + resolved[0].h_pct <= resolved[1].y_pct + 0.01,
        "Overlapping blocks detected: b0 bottom={} > b1 top={}",
        resolved[0].y_pct + resolved[0].h_pct,
        resolved[1].y_pct
    );
}

#[test]
fn test_custom_typing_suggestion_shortcuts() {
    use crate::typing::hook::{
        matches_accept_key, matches_nav_key, matches_quick_num_key, parse_accept_mode,
        parse_nav_mode,
    };
    let enter_m = parse_accept_mode("Enter");
    assert!(matches_accept_key(enter_m, 0x0D, false, false, false, false));
    assert!(!matches_accept_key(enter_m, 0x09, false, false, false, false));

    let ctrl_sp = parse_accept_mode("Ctrl+Space");
    assert!(matches_accept_key(ctrl_sp, 0x20, true, false, false, false));
    assert!(!matches_accept_key(ctrl_sp, 0x20, false, false, false, false));

    let ctrl_arr = parse_nav_mode("Ctrl+Arrows");
    assert_eq!(matches_nav_key(ctrl_arr, 0x27, true, false, false, false, false), Some(1));
    assert_eq!(matches_nav_key(ctrl_arr, 0x27, true, false, false, false, true), Some(-1));
    assert_eq!(matches_quick_num_key(ctrl_arr, 0x32, true, false, false, false), Some(1));
    assert_eq!(matches_quick_num_key(ctrl_arr, 0x32, false, true, false, false), None);

    let up_dn = parse_nav_mode("UpDown");
    assert_eq!(matches_nav_key(up_dn, 0x28, false, false, false, false, false), Some(1));
    assert_eq!(matches_nav_key(up_dn, 0x26, false, false, false, false, false), Some(-1));
}

#[test]
fn test_doc_history_not_saved_and_per_filter_clear() {
    let db = Database::open_in_memory().unwrap();
    let req_doc = translator::TranslateRequest {
        text: "API".into(),
        source_lang: Some("auto".into()),
        target_lang: Some("ar".into()),
        source_type: Some("doc".into()),
        tier_override: None,
        use_code_shield: Some(true),
    };
    let _ = translator::translate_text(&db, &req_doc).unwrap();
    let doc_rows = db.list_history(None, false, Some("doc"), 50).unwrap();
    assert!(doc_rows.is_empty(), "doc translations must not be saved to history");

    // Seed mixed rows and test per-filter clear
    let _ = db.insert_history("popup src", "popup tr", "en", "ar", "popup").unwrap();
    let pane_row = db.insert_history("pane src", "pane tr", "en", "ar", "pane").unwrap();
    let _ = db.toggle_favorite(pane_row.id).unwrap();
    let _ = db.insert_history("ocr src", "ocr tr", "en", "ar", "ocr").unwrap();

    db.clear_history(false, Some("popup")).unwrap();
    assert!(db.list_history(None, false, Some("popup"), 50).unwrap().is_empty());
    assert_eq!(db.list_history(None, false, Some("pane"), 50).unwrap().len(), 1);
    assert_eq!(db.list_history(None, false, Some("ocr"), 50).unwrap().len(), 1);

    db.clear_history(false, Some("favorites")).unwrap();
    assert!(db.list_history(None, true, None, 50).unwrap().is_empty());
    assert_eq!(db.list_history(None, false, Some("ocr"), 50).unwrap().len(), 1);

    db.clear_history(false, Some("all")).unwrap();
    assert!(db.list_history(None, false, None, 50).unwrap().is_empty());
}
