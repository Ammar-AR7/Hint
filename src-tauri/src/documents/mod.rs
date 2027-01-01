pub mod pdf_parser;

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
    pub needs_ocr: bool,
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

    let (segments, notice, needs_ocr) = match ext.as_str() {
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
            (segs, None, false)
        }
        "docx" => {
            let texts = extract_xml_text_from_zip(path, &["word/document.xml"], b"w:t")?;
            let segs = texts
                .chunks(6)
                .enumerate()
                .map(|(i, chunk)| DocumentSegment {
                    index: i + 1,
                    original: chunk.join("\n"),
                    translated: String::new(),
                })
                .collect();
            (segs, None, false)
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
            (segs, None, false)
        }
        "pdf" => {
            let bytes = std::fs::read(path).map_err(|e| format!("Failed reading PDF: {e}"))?;
            let pages = pdf_parser::extract_pdf_pages(&bytes)?;
            let mut segs = Vec::with_capacity(pages.len());
            let mut ocr_needed_count = 0usize;

            for page in pages {
                let mut text = page.text;
                if page.needs_ocr {
                    // Attempt automatic Windows Native OCR on scanned/image-only PDF pages
                    if let Ok(ocr_text) = ocr_pdf_page(path, (page.page_number - 1) as u32) {
                        let cleaned = ocr_text.trim().to_string();
                        if cleaned.chars().filter(|c| c.is_alphanumeric()).count() >= 6 {
                            text = cleaned;
                        } else {
                            ocr_needed_count += 1;
                        }
                    } else {
                        ocr_needed_count += 1;
                    }
                }
                segs.push(DocumentSegment {
                    index: page.page_number,
                    original: text,
                    translated: String::new(),
                });
            }

            let all_empty = segs.iter().all(|s| s.original.trim().is_empty());
            let notice = if all_empty {
                Some(format!(
                    "يبدو أن ملف PDF ({}) عبارة عن صفحات مصوّرة دون نص قابل للاستخراج، ولم يعثر محرك Windows OCR على نص واضح. تأكد من تثبيت حزمة اللغة المطلوبة لـ Windows OCR.",
                    file_name
                ))
            } else if ocr_needed_count > 0 {
                Some(format!(
                    "تم استخراج نص {} صفحة من {}، وتحتاج {} صفحة مصوّرة إلى لغة OCR مناسبة في Windows.",
                    segs.len().saturating_sub(ocr_needed_count),
                    segs.len(),
                    ocr_needed_count
                ))
            } else {
                None
            };
            (segs, notice, all_empty)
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
        needs_ocr,
    })
}

/// Renders a single PDF page natively via `Windows.Data.Pdf` and extracts text
/// via `Windows.Media.Ocr` completely offline.
#[cfg(target_os = "windows")]
pub fn ocr_pdf_page(path: &Path, page_index: u32) -> Result<String, String> {
    use windows::core::HSTRING;
    use windows::Data::Pdf::PdfDocument;
    use windows::Graphics::Imaging::BitmapDecoder;
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::InMemoryRandomAccessStream;

    let full_path = std::fs::canonicalize(path)
        .map_err(|e| format!("Failed resolving PDF path: {e}"))?;
    let clean_path = full_path
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string();

    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(clean_path))
        .map_err(|e| format!("StorageFile failed: {e}"))?
        .join()
        .map_err(|e| format!("StorageFile join failed: {e}"))?;
    let doc = PdfDocument::LoadFromFileAsync(&file)
        .map_err(|e| format!("PdfDocument load failed: {e}"))?
        .join()
        .map_err(|e| format!("PdfDocument join failed: {e}"))?;
    let count = doc.PageCount().map_err(|e| format!("PageCount failed: {e}"))?;
    if page_index >= count {
        return Err(format!("Page index {page_index} out of range ({count})"));
    }
    let page = doc
        .GetPage(page_index)
        .map_err(|e| format!("GetPage failed: {e}"))?;
    let stream = InMemoryRandomAccessStream::new()
        .map_err(|e| format!("InMemoryRandomAccessStream failed: {e}"))?;
    page.RenderToStreamAsync(&stream)
        .map_err(|e| format!("RenderToStreamAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("RenderToStreamAsync join failed: {e}"))?;
    let _ = stream.Seek(0);

    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|e| format!("BitmapDecoder failed: {e}"))?
        .join()
        .map_err(|e| format!("BitmapDecoder join failed: {e}"))?;
    let bitmap = decoder
        .GetSoftwareBitmapAsync()
        .map_err(|e| format!("GetSoftwareBitmapAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("GetSoftwareBitmapAsync join failed: {e}"))?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|e| format!("OcrEngine failed: {e}"))?;
    let ocr = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| format!("RecognizeAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("RecognizeAsync join failed: {e}"))?;
    ocr.Text()
        .map(|s| s.to_string())
        .map_err(|e| format!("OCR text failed: {e}"))
}

#[cfg(not(target_os = "windows"))]
pub fn ocr_pdf_page(_path: &Path, _page_index: u32) -> Result<String, String> {
    Err("Native PDF OCR is only available on Windows".into())
}

pub fn translate_document(
    db: &Database,
    path_str: &str,
    target_lang: &str,
) -> Result<DocumentPreview, String> {
    let mut preview = extract_document_segments(path_str)?;
    for seg in &mut preview.segments {
        if seg.original.trim().is_empty() {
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

/// Rich Dual Export: supports "bilingual" (original + translation side-by-side)
/// and "translated_only" in styled DOCX (Word), printable HTML (PDF), MD, or TXT.
pub fn export_document(
    segments: &[DocumentSegment],
    dest_path: &str,
    mode: &str,   // "bilingual" | "translated_only"
    format: &str, // "md" | "txt" | "docx" | "html"
) -> Result<String, String> {
    let bilingual = mode == "bilingual";
    match format.to_ascii_lowercase().as_str() {
        "txt" => {
            let mut out = String::new();
            for seg in segments {
                out.push_str(&format!("=== الصفحة {} ===\n", seg.index));
                if bilingual && !seg.original.trim().is_empty() {
                    out.push_str(&seg.original);
                    out.push_str("\n---\n");
                }
                out.push_str(if seg.translated.trim().is_empty() {
                    &seg.original
                } else {
                    &seg.translated
                });
                out.push_str("\n\n");
            }
            std::fs::write(dest_path, out).map_err(|e| e.to_string())?;
        }
        "html" | "htm" => {
            let mut body = String::new();
            for seg in segments {
                let orig_html = format_text_as_html(&seg.original);
                let tr_src = if seg.translated.trim().is_empty() {
                    &seg.original
                } else {
                    &seg.translated
                };
                let tr_html = format_text_as_html(tr_src);
                if bilingual {
                    body.push_str(&format!(
                        r#"<section class="page-card">
  <div class="page-badge">صفحة / Page {idx}</div>
  <div class="row">
    <div class="col orig" dir="ltr"><h4>الأصل / Original</h4>{orig_html}</div>
    <div class="col tr" dir="rtl"><h4>الترجمة العربية</h4>{tr_html}</div>
  </div>
</section>"#,
                        idx = seg.index
                    ));
                } else {
                    body.push_str(&format!(
                        r#"<section class="page-card">
  <div class="page-badge">صفحة {idx}</div>
  <div class="single" dir="rtl">{tr_html}</div>
</section>"#,
                        idx = seg.index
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
  @page {{ size: A4; margin: 16mm; }}
  * {{ box-sizing: border-box; }}
  body {{
    font-family: 'Segoe UI', 'Noto Sans Arabic', 'IBM Plex Sans Arabic', Tahoma, sans-serif;
    margin: 0; padding: 28px; color: #1F2933; background: #F6F4EF; line-height: 1.75;
  }}
  header {{
    max-width: 1080px; margin: 0 auto 24px; padding: 18px 24px;
    background: #FFFFFF; border: 1px solid #E5E0D5; border-radius: 14px;
    display: flex; align-items: center; justify-content: space-between;
  }}
  header h1 {{ font-size: 20px; margin: 0; color: #2B4C6F; }}
  header span {{ font-size: 12px; color: #3B8070; font-weight: 600; }}
  .page-card {{
    max-width: 1080px; margin: 0 auto 20px; padding: 22px 26px;
    background: #FFFFFF; border: 1px solid #E5E0D5; border-radius: 14px;
    box-shadow: 0 2px 10px rgba(31,41,51,0.04);
    break-inside: avoid; page-break-after: always;
  }}
  .page-card:last-child {{ page-break-after: auto; }}
  .page-badge {{
    display: inline-block; font-size: 11px; font-weight: 700;
    color: #2B4C6F; background: rgba(43,76,111,0.08);
    padding: 3px 10px; border-radius: 999px; margin-bottom: 14px;
  }}
  .row {{ display: grid; grid-template-columns: 1fr 1fr; gap: 22px; }}
  .col h4 {{ margin: 0 0 10px; font-size: 12px; color: #52606D; border-bottom: 1px solid #E5E0D5; padding-bottom: 6px; }}
  .col p, .single p {{ margin: 0 0 8px; font-size: 14px; }}
  .orig {{ color: #3E4C59; border-right: 1px solid #ECE8E1; padding-right: 16px; }}
  .tr {{ color: #1F2933; }}
  .single {{ font-size: 15px; color: #1F2933; }}
  h3.doc-h {{ margin: 8px 0 6px; font-size: 16px; color: #2B4C6F; }}
  code {{ font-family: 'JetBrains Mono', Consolas, monospace; font-size: 0.9em; background: #F0ECE3; padding: 1px 5px; border-radius: 4px; }}
  @media print {{
    body {{ background: #FFFFFF; padding: 0; }}
    header, .page-card {{ box-shadow: none; border-color: #DCD6C8; }}
  }}
</style>
</head>
<body>
<header>
  <h1>Hint — مستند مترجم</h1>
  <span>Offline Translation • Print to PDF</span>
</header>
{body}
</body>
</html>"#
            );
            std::fs::write(dest_path, html).map_err(|e| e.to_string())?;
        }
        "docx" => {
            // Proper styled Word .docx with RTL paragraphs, headings, styles, and
            // a 2-column side-by-side table for bilingual mode.
            let file = File::create(dest_path).map_err(|e| e.to_string())?;
            let mut zip = ZipWriter::new(file);
            let opts = SimpleFileOptions::default();

            let mut body_xml = String::new();
            body_xml.push_str(
                r#"<w:p><w:pPr><w:pStyle w:val="Title"/><w:bidi/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Segoe UI" w:hAnsi="Segoe UI" w:cs="Noto Sans Arabic"/><w:color w:val="2B4C6F"/><w:b/><w:sz w:val="36"/><w:rtl/></w:rPr><w:t>Hint — مستند مترجم</w:t></w:r></w:p>"#,
            );

            for (pos, seg) in segments.iter().enumerate() {
                let page_label = format!("صفحة / Page {}", seg.index);
                body_xml.push_str(&format!(
                    r#"<w:p><w:pPr><w:spacing w:before="200" w:after="100"/><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="4" w:color="E5E0D5"/></w:pBdr></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Segoe UI" w:hAnsi="Segoe UI" w:cs="Noto Sans Arabic"/><w:color w:val="3B8070"/><w:b/><w:sz w:val="22"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
                    escape_xml(&page_label)
                ));

                let tr_text = if seg.translated.trim().is_empty() {
                    &seg.original
                } else {
                    &seg.translated
                };

                if bilingual {
                    let orig_ps = text_to_docx_paragraphs(&seg.original, false, "3E4C59");
                    let tr_ps = text_to_docx_paragraphs(tr_text, true, "1F2933");
                    body_xml.push_str(&format!(
                        r#"<w:tbl>
  <w:tblPr>
    <w:tblW w:w="5000" w:type="pct"/>
    <w:tblBorders>
      <w:top w:val="single" w:sz="4" w:color="E5E0D5"/>
      <w:left w:val="single" w:sz="4" w:color="E5E0D5"/>
      <w:bottom w:val="single" w:sz="4" w:color="E5E0D5"/>
      <w:right w:val="single" w:sz="4" w:color="E5E0D5"/>
      <w:insideV w:val="single" w:sz="4" w:color="E5E0D5"/>
    </w:tblBorders>
    <w:tblCellMar><w:top w:w="120" w:type="dxa"/><w:left w:w="140" w:type="dxa"/><w:bottom w:w="120" w:type="dxa"/><w:right w:w="140" w:type="dxa"/></w:tblCellMar>
  </w:tblPr>
  <w:tr>
    <w:tc><w:tcPr><w:tcW w:w="2500" w:type="pct"/><w:shd w:fill="FAF8F4"/></w:tcPr>{orig_ps}</w:tc>
    <w:tc><w:tcPr><w:tcW w:w="2500" w:type="pct"/><w:shd w:fill="FFFFFF"/></w:tcPr>{tr_ps}</w:tc>
  </w:tr>
</w:tbl>"#
                    ));
                } else {
                    body_xml.push_str(&text_to_docx_paragraphs(tr_text, true, "1F2933"));
                }

                if pos + 1 < segments.len() {
                    body_xml.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
                }
            }

            body_xml.push_str(
                r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1080" w:right="1080" w:bottom="1080" w:left="1080"/></w:sectPr>"#,
            );

            let doc_xml = format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>{body_xml}</w:body>
</w:document>"#
            );
            let styles_xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Segoe UI" w:hAnsi="Segoe UI" w:cs="Noto Sans Arabic"/><w:sz w:val="22"/><w:szCs w:val="22"/><w:color w:val="1F2933"/></w:rPr></w:rPrDefault></w:docDefaults>
  <w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:rPr><w:b/><w:sz w:val="36"/><w:color w:val="2B4C6F"/></w:rPr></w:style>
</w:styles>"#;

            zip.start_file("[Content_Types].xml", opts).map_err(|e| e.to_string())?;
            zip.write_all(
                br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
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

            zip.start_file("word/_rels/document.xml.rels", opts).map_err(|e| e.to_string())?;
            zip.write_all(
                br#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#,
            )
            .map_err(|e| e.to_string())?;

            zip.start_file("word/styles.xml", opts).map_err(|e| e.to_string())?;
            zip.write_all(styles_xml.as_bytes()).map_err(|e| e.to_string())?;

            zip.start_file("word/document.xml", opts).map_err(|e| e.to_string())?;
            zip.write_all(doc_xml.as_bytes()).map_err(|e| e.to_string())?;
            zip.finish().map_err(|e| e.to_string())?;
        }
        _ => {
            let mut out = String::from("# Hint Translated Document\n\n");
            for seg in segments {
                out.push_str(&format!("## Page {}\n\n", seg.index));
                if bilingual && !seg.original.trim().is_empty() {
                    let quoted = seg.original.replace('\n', "\n> ");
                    out.push_str(&format!("> {quoted}\n\n"));
                }
                let tr = if seg.translated.trim().is_empty() {
                    &seg.original
                } else {
                    &seg.translated
                };
                out.push_str(&format!("<div dir=\"rtl\">{tr}</div>\n\n---\n\n"));
            }
            std::fs::write(dest_path, out).map_err(|e| e.to_string())?;
        }
    }
    Ok(dest_path.to_string())
}

fn format_text_as_html(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let esc = escape_xml(trimmed);
        if let Some(h) = trimmed.strip_prefix("# ") {
            out.push_str(&format!(r#"<h3 class="doc-h">{}</h3>"#, escape_xml(h)));
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            out.push_str(&format!(r#"<h3 class="doc-h">{}</h3>"#, escape_xml(h)));
        } else {
            out.push_str(&format!("<p>{esc}</p>"));
        }
    }
    if out.is_empty() {
        out.push_str("<p>&nbsp;</p>");
    }
    out
}

fn text_to_docx_paragraphs(text: &str, rtl: bool, color: &str) -> String {
    let mut out = String::new();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return r#"<w:p><w:r><w:t></w:t></w:r></w:p>"#.to_string();
    }
    for line in lines {
        let esc = escape_xml(line.trim());
        let is_heading = line.trim_start().starts_with('#');
        let clean = if is_heading {
            escape_xml(line.trim().trim_start_matches('#').trim())
        } else {
            esc
        };
        let ppr = if rtl {
            r#"<w:pPr><w:bidi/><w:spacing w:after="80"/></w:pPr>"#
        } else {
            r#"<w:pPr><w:spacing w:after="80"/></w:pPr>"#
        };
        let r_color = if is_heading { "2B4C6F" } else { color };
        let bold = if is_heading { "<w:b/>" } else { "" };
        let sz = if is_heading { "26" } else { "21" };
        let rtl_r = if rtl { "<w:rtl/>" } else { "" };
        out.push_str(&format!(
            r#"<w:p>{ppr}<w:r><w:rPr><w:rFonts w:ascii="Segoe UI" w:hAnsi="Segoe UI" w:cs="Noto Sans Arabic"/><w:color w:val="{r_color}"/>{bold}<w:sz w:val="{sz}"/><w:szCs w:val="{sz}"/>{rtl_r}</w:rPr><w:t xml:space="preserve">{clean}</w:t></w:r></w:p>"#
        ));
    }
    out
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
            let joined = collect_xml_tag_text(&xml, b"a:t").join("\n");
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
