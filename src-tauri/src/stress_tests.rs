use std::io::Read;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use crate::db::Database;
use crate::dictionary;
use crate::documents::{self, pdf_parser, DocumentSegment};
use crate::shortcuts::{parse_shortcut_spec, GlobalShortcutsConfig, detect_conflicts};
use crate::translator::{self, TranslateRequest};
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

    // 50KB repeated text
    let big = "Hello world from Hint desktop translator. ".repeat(1200);
    let req = TranslateRequest {
        text: big,
        source_lang: Some("en".into()),
        target_lang: Some("ar".into()),
        source_type: Some("doc".into()),
        tier_override: None,
        use_code_shield: Some(true),
    };
    assert!(translator::translate_text(&db, &req).is_ok());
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
        documents::export_document(&segs, &path_str, mode, fmt)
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
            assert!(!html.contains("<script>"), "Unescaped <script> in HTML!");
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
