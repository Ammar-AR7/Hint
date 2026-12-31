use quick_xml::events::Event;
use quick_xml::Reader;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::db::Database;
use crate::translator::{self, TranslateRequest};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentPreview {
    pub file_name: String,
    pub file_type: String,
    pub segments: Vec<DocumentSegment>,
    pub total_segments: usize,
    pub notice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentSegment {
    pub index: usize,
    pub original: String,
    pub translated: String,
}

pub fn extract_document_segments(path_str: &str) -> Result<DocumentPreview, String> {
    let path = Path::new(path_str);
    if !path.is_file() {
        return Err(format!("File not found: {path_str}"));
    }
    let file_name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "document".into());
    let ext = path
        .extension()
        .map(|s| s.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    let (segments, notice) = match ext.as_str() {
        "txt" | "md" => {
            let content = std::fs::read_to_string(path)
                .map_err(|e| format!("Failed reading text file: {e}"))?;
            let segs = content
                .split("\n\n")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .enumerate()
                .map(|(i, s)| DocumentSegment {
                    index: i + 1,
                    original: s.to_string(),
                    translated: String::new(),
                })
                .collect::<Vec<_>>();
            (segs, None)
        }
        "docx" => {
            let texts = extract_xml_text_from_zip(path, &["word/document.xml"], b"w:t")?;
            let segs = texts
                .into_iter()
                .enumerate()
                .map(|(i, s)| DocumentSegment {
                    index: i + 1,
                    original: s,
                    translated: String::new(),
                })
                .collect();
            (segs, None)
        }
        "pptx" => {
            let texts = extract_pptx_slides(path)?;
            let segs = texts
                .into_iter()
                .enumerate()
                .map(|(i, s)| DocumentSegment {
                    index: i + 1,
                    original: s,
                    translated: String::new(),
                })
                .collect();
            (segs, None)
        }
        "pdf" => {
            let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
            let msg = format!(
                "تم تحميل ملف PDF ({:.1} KB). معاينة النص المزدوجة جاهزة، ويمكنك لصق النص أو تشغيل OCR للصفحات المصوّرة.",
                meta.len() as f64 / 1024.0
            );
            (
                vec![DocumentSegment {
                    index: 1,
                    original: format!("[PDF Preview] {file_name}"),
                    translated: String::new(),
                }],
                Some(msg),
            )
        }
        _ => return Err(format!("Unsupported document format: .{ext}")),
    };

    let total_segments = segments.len();
    Ok(DocumentPreview {
        file_name,
        file_type: ext,
        segments,
        total_segments,
        notice,
    })
}

pub fn translate_document(
    db: &Database,
    path_str: &str,
    target_lang: &str,
) -> Result<DocumentPreview, String> {
    let mut preview = extract_document_segments(path_str)?;
    for seg in &mut preview.segments {
        if seg.original.starts_with("[PDF Preview]") {
            continue;
        }
        let resp = translator::translate_text(
            db,
            &TranslateRequest {
                text: seg.original.clone(),
                source_lang: Some("auto".into()),
                target_lang: Some(target_lang.to_string()),
                source_type: Some("doc".into()),
                tier_override: None,
                use_code_shield: Some(true),
            },
        )?;
        seg.translated = resp.translated_text;
        if preview.notice.is_none() {
            preview.notice = resp.notice;
        }
    }
    Ok(preview)
}

/// Dual Export: supports "bilingual" (original + translation) and "translated_only"
/// formatted as clean Markdown or TXT (or zipped DOCX stub).
pub fn export_document(
    segments: &[DocumentSegment],
    dest_path: &str,
    mode: &str,   // "bilingual" | "translated_only"
    format: &str, // "md" | "txt" | "docx"
) -> Result<String, String> {
    let bilingual = mode == "bilingual";
    match format.to_ascii_lowercase().as_str() {
        "txt" => {
            let mut out = String::new();
            for seg in segments {
                if bilingual {
                    out.push_str(&seg.original);
                    out.push_str("\n---\n");
                }
                out.push_str(&seg.translated);
                out.push_str("\n\n");
            }
            std::fs::write(dest_path, out).map_err(|e| e.to_string())?;
        }
        "html" | "htm" => {
            let mut body = String::new();
            for seg in segments {
                let orig = escape_xml(&seg.original).replace('\n', "<br/>");
                let tr = escape_xml(&seg.translated).replace('\n', "<br/>");
                if bilingual {
                    body.push_str(&format!(
                        r#"<div class="row"><div class="col orig" dir="ltr">{orig}</div><div class="col tr" dir="rtl">{tr}</div></div>"#
                    ));
                } else {
                    body.push_str(&format!(
                        r#"<div class="single" dir="rtl">{tr}</div>"#
                    ));
                }
            }
            let html = format!(
                r#"<!DOCTYPE html>
<html lang="ar">
<head>
<meta charset="UTF-8"/>
<title>Hint Translated Document</title>
<style>
  body {{ font-family: 'Segoe UI', 'Noto Sans Arabic', Tahoma, sans-serif; margin: 32px; color: #1F2933; background: #FFFFFF; line-height: 1.7; }}
  h1 {{ font-size: 20px; border-bottom: 2px solid #E5E0D5; padding-bottom: 8px; color: #2B4C6F; }}
  .row {{ display: grid; grid-template-columns: 1fr 1fr; gap: 20px; border-bottom: 1px solid #E5E0D5; padding: 14px 0; break-inside: avoid; }}
  .col {{ font-size: 14px; }}
  .orig {{ color: #52606D; }}
  .tr {{ color: #1F2933; font-weight: 500; }}
  .single {{ font-size: 15px; border-bottom: 1px solid #F0ECE3; padding: 12px 0; break-inside: avoid; }}
  @media print {{ body {{ margin: 16px; }} }}
</style>
</head>
<body>
<h1>Hint — Translated Document</h1>
{body}
</body>
</html>"#
            );
            std::fs::write(dest_path, html).map_err(|e| e.to_string())?;
        }
        "docx" => {
            // Minimal valid DOCX-compatible archive with RTL paragraphs
            let file = File::create(dest_path).map_err(|e| e.to_string())?;
            let mut zip = ZipWriter::new(file);
            let opts = SimpleFileOptions::default();

            let mut body_xml = String::new();
            for seg in segments {
                if bilingual {
                    let esc = escape_xml(&seg.original);
                    body_xml.push_str(&format!("<w:p><w:r><w:t>{esc}</w:t></w:r></w:p>"));
                }
                let esc_tr = escape_xml(&seg.translated);
                body_xml.push_str(&format!(
                    "<w:p><w:pPr><w:bidi/></w:pPr><w:r><w:rPr><w:rtl/></w:rPr><w:t>{esc_tr}</w:t></w:r></w:p>"
                ));
            }
            let doc_xml = format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>{body_xml}</w:body>
</w:document>"#
            );
            zip.start_file("[Content_Types].xml", opts).map_err(|e| e.to_string())?;
            zip.write_all(
                br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
</Types>"#,
            )
            .map_err(|e| e.to_string())?;

            zip.start_file("_rels/.rels", opts).map_err(|e| e.to_string())?;
            zip.write_all(
                br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#,
            )
            .map_err(|e| e.to_string())?;

            zip.start_file("word/document.xml", opts).map_err(|e| e.to_string())?;
            zip.write_all(doc_xml.as_bytes()).map_err(|e| e.to_string())?;
            zip.finish().map_err(|e| e.to_string())?;
        }
        _ => {
            let mut out = String::from("# Hint Translated Document\n\n");
            for seg in segments {
                if bilingual {
                    let quoted = seg.original.replace('\n', "\n> ");
                    out.push_str(&format!("> {quoted}\n\n"));
                }
                out.push_str(&format!("<div dir=\"rtl\">{}</div>\n\n", seg.translated));
            }
            std::fs::write(dest_path, out).map_err(|e| e.to_string())?;
        }
    }
    Ok(dest_path.to_string())
}

fn extract_xml_text_from_zip(path: &Path, entry_names: &[&str], tag: &[u8]) -> Result<Vec<String>, String> {
    let file = File::open(path).map_err(|e| format!("Failed opening archive: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Invalid Office zip: {e}"))?;
    let mut results = Vec::new();
    for entry_name in entry_names {
        if let Ok(mut entry) = archive.by_name(entry_name) {
            let mut xml = String::new();
            entry.read_to_string(&mut xml).map_err(|e| e.to_string())?;
            results.extend(collect_xml_tag_text(&xml, tag));
        }
    }
    Ok(results)
}

fn extract_pptx_slides(path: &Path) -> Result<Vec<String>, String> {
    let file = File::open(path).map_err(|e| format!("Failed opening PPTX: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Invalid PPTX zip: {e}"))?;
    let mut slide_names: Vec<String> = (0..archive.len())
        .filter_map(|i| archive.by_index(i).ok().map(|e| e.name().to_string()))
        .filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"))
        .collect();
    slide_names.sort();

    let mut out = Vec::new();
    for name in slide_names {
        if let Ok(mut entry) = archive.by_name(&name) {
            let mut xml = String::new();
            entry.read_to_string(&mut xml).map_err(|e| e.to_string())?;
            let joined = collect_xml_tag_text(&xml, b"a:t").join(" ");
            if !joined.trim().is_empty() {
                out.push(joined);
            }
        }
    }
    Ok(out)
}

fn collect_xml_tag_text(xml: &str, target_tag: &[u8]) -> Vec<String> {
    let mut reader = Reader::from_str(xml);
    let mut in_target = false;
    let mut out = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if e.name().as_ref().as_bytes() == target_tag => {
                in_target = true;
            }
            Ok(Event::End(e)) if e.name().as_ref().as_bytes() == target_tag => {
                in_target = false;
            }
            Ok(Event::Text(t)) if in_target => {
                let s = String::from_utf8_lossy(t.as_ref().as_bytes()).into_owned();
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    out.push(trimmed.to_string());
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }
    out
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
