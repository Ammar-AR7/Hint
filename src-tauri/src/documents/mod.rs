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
use crate::translator::{self, llama_engine, TranslateRequest};
use crate::tts::encode_base64;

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
pub struct PageLayoutBlock {
    pub id: usize,
    pub x_pct: f32,
    pub y_pct: f32,
    pub w_pct: f32,
    pub h_pct: f32,
    pub original: String,
    #[serde(default)]
    pub translated: String,
    pub bg_hex: String,
    pub text_hex: String,
    pub font_scale: f32,
    pub is_heading: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentSegment {
    pub index: usize,
    pub original: String,
    pub translated: String,
    #[serde(default)]
    pub page_width: Option<f32>,
    #[serde(default)]
    pub page_height: Option<f32>,
    #[serde(default)]
    pub page_image_base64: Option<String>,
    #[serde(default)]
    pub layout_blocks: Vec<PageLayoutBlock>,
}

const MAX_VISUAL_PDF_PAGES: usize = 60;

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
                    page_width: None,
                    page_height: None,
                    page_image_base64: None,
                    layout_blocks: Vec::new(),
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
                    page_width: None,
                    page_height: None,
                    page_image_base64: None,
                    layout_blocks: Vec::new(),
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
                    page_width: None,
                    page_height: None,
                    page_image_base64: None,
                    layout_blocks: Vec::new(),
                })
                .collect();
            (segs, None, false)
        }
        "pdf" => extract_pdf_with_visual_layout(path, &file_name)?,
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

fn extract_pdf_with_visual_layout(
    path: &Path,
    file_name: &str,
) -> Result<(Vec<DocumentSegment>, Option<String>, bool), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Failed reading PDF: {e}"))?;
    let pages = pdf_parser::extract_pdf_pages(&bytes)?;
    let prefer_arabic = pages.iter().filter(|p| p.likely_arabic).count() * 2 >= pages.len().max(1);

    let mut segs: Vec<DocumentSegment> = Vec::with_capacity(pages.len());
    let mut corrupted_count = 0usize;
    let mut ocr_empty_count = 0usize;

    #[cfg(target_os = "windows")]
    let pdf_doc = load_winrt_pdf_document(path).ok();

    for page in &pages {
        let p_idx = (page.page_number - 1) as u32;
        let is_corrupted = pdf_parser::has_corrupted_arabic_cmap(&page.text);
        if is_corrupted {
            corrupted_count += 1;
        }
        let mut text = if is_corrupted {
            String::new()
        } else {
            page.text.clone()
        };
        let mut page_width = None;
        let mut page_height = None;
        let mut page_image_base64 = None;
        let mut layout_blocks = Vec::new();

        #[cfg(target_os = "windows")]
        if let Some(ref doc) = pdf_doc {
            if (p_idx as usize) < MAX_VISUAL_PDF_PAGES {
                let page_prefer_ar = page.likely_arabic || prefer_arabic;
                if let Ok(visual) = render_and_ocr_winrt_page(doc, p_idx, page_prefer_ar) {
                    page_width = Some(visual.width);
                    page_height = Some(visual.height);
                    page_image_base64 = Some(visual.png_base64);
                    if !visual.blocks.is_empty() {
                        let ocr_joined = visual
                            .blocks
                            .iter()
                            .map(|b| b.original.as_str())
                            .collect::<Vec<_>>()
                            .join("\n\n");
                        // Prefer clean grouped OCR blocks when source text was empty,
                        // corrupted Arabic CMap, or fragmented vertically across lines
                        if text.trim().is_empty()
                            || page.needs_ocr
                            || is_corrupted
                            || visual.blocks.len() >= 1
                        {
                            text = ocr_joined;
                        }
                        layout_blocks = visual.blocks;
                    }
                }
            } else if page.needs_ocr || is_corrupted {
                let page_prefer_ar = page.likely_arabic || prefer_arabic;
                if let Ok(ocr_txt) = ocr_winrt_page_text_only(doc, p_idx, page_prefer_ar) {
                    let cleaned = ocr_txt.trim().to_string();
                    if cleaned.chars().filter(|c| c.is_alphanumeric()).count() >= 6 {
                        text = cleaned;
                    }
                }
            }
        }

        if text.trim().is_empty() {
            ocr_empty_count += 1;
        }

        segs.push(DocumentSegment {
            index: page.page_number,
            original: text,
            translated: String::new(),
            page_width,
            page_height,
            page_image_base64,
            layout_blocks,
        });
    }

    let all_empty = segs.iter().all(|s| s.original.trim().is_empty());
    let notice = if all_empty {
        Some(format!(
            "يبدو أن ملف PDF ({}) عبارة عن صفحات مصوّرة دون نص قابل للاستخراج، ولم يعثر محرك Windows OCR على نص واضح. تأكد من تثبيت حزمة اللغة المطلوبة لـ Windows OCR.",
            file_name
        ))
    } else if corrupted_count > 0 && ocr_empty_count == 0 {
        Some(format!(
            "تم اكتشاف ترميز خطوط عربية غير قياسي في {} صفحة، وتمت قراءتها تلقائياً عبر Windows Arabic OCR بدقة عالية مع حفظ تنسيق الصفحات.",
            corrupted_count
        ))
    } else if ocr_empty_count > 0 {
        Some(format!(
            "تم استخراج نص {} صفحة من {}، وتحتاج {} صفحة مصوّرة إلى لغة OCR مناسبة في Windows.",
            segs.len().saturating_sub(ocr_empty_count),
            segs.len(),
            ocr_empty_count
        ))
    } else if pages.len() > MAX_VISUAL_PDF_PAGES {
        Some(format!(
            "تم تفعيل العرض المرئي المطابق للمصدر لأول {} صفحة من أصل {} للحفاظ على سرعة الأداء والذاكرة.",
            MAX_VISUAL_PDF_PAGES,
            pages.len()
        ))
    } else {
        None
    };

    Ok((segs, notice, all_empty))
}

#[cfg(target_os = "windows")]
struct VisualPageData {
    width: f32,
    height: f32,
    png_base64: String,
    blocks: Vec<PageLayoutBlock>,
}

#[cfg(target_os = "windows")]
fn load_winrt_pdf_document(path: &Path) -> Result<windows::Data::Pdf::PdfDocument, String> {
    use windows::core::HSTRING;
    use windows::Data::Pdf::PdfDocument;
    use windows::Storage::StorageFile;

    let full_path =
        std::fs::canonicalize(path).map_err(|e| format!("Failed resolving PDF path: {e}"))?;
    let clean_path = full_path
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string();

    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(clean_path))
        .map_err(|e| format!("StorageFile failed: {e}"))?
        .join()
        .map_err(|e| format!("StorageFile join failed: {e}"))?;
    PdfDocument::LoadFromFileAsync(&file)
        .map_err(|e| format!("PdfDocument load failed: {e}"))?
        .join()
        .map_err(|e| format!("PdfDocument join failed: {e}"))
}

#[cfg(target_os = "windows")]
fn create_ocr_engine(prefer_arabic: bool) -> Result<windows::Media::Ocr::OcrEngine, String> {
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Media::Ocr::OcrEngine;

    if prefer_arabic {
        if let Ok(lang) = Language::CreateLanguage(&HSTRING::from("ar-SA")) {
            if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
                return Ok(engine);
            }
        }
    } else if let Ok(lang) = Language::CreateLanguage(&HSTRING::from("en-US")) {
        if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&lang) {
            return Ok(engine);
        }
    }
    OcrEngine::TryCreateFromUserProfileLanguages().map_err(|e| format!("OcrEngine failed: {e}"))
}

#[cfg(target_os = "windows")]
fn render_page_png_bytes(
    doc: &windows::Data::Pdf::PdfDocument,
    page_index: u32,
    target_width: u32,
) -> Result<(Vec<u8>, f32, f32), String> {
    use windows::Data::Pdf::PdfPageRenderOptions;
    use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};

    let count = doc.PageCount().map_err(|e| format!("PageCount failed: {e}"))?;
    if page_index >= count {
        return Err(format!("Page index {page_index} out of range ({count})"));
    }
    let page = doc
        .GetPage(page_index)
        .map_err(|e| format!("GetPage failed: {e}"))?;
    let size = page.Size().map_err(|e| format!("Page Size failed: {e}"))?;
    let orig_w = size.Width.max(1.0);
    let orig_h = size.Height.max(1.0);

    let opts = PdfPageRenderOptions::new().map_err(|e| format!("RenderOptions failed: {e}"))?;
    let _ = opts.SetDestinationWidth(target_width);
    let target_h = ((orig_h / orig_w) * target_width as f32).round().max(1.0) as u32;
    let _ = opts.SetDestinationHeight(target_h);

    let stream = InMemoryRandomAccessStream::new()
        .map_err(|e| format!("InMemoryRandomAccessStream failed: {e}"))?;
    page.RenderWithOptionsToStreamAsync(&stream, &opts)
        .map_err(|e| format!("RenderWithOptionsToStreamAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("RenderWithOptionsToStreamAsync join failed: {e}"))?;

    let stream_len = stream.Size().map_err(|e| format!("Stream Size failed: {e}"))? as usize;
    let _ = stream.Seek(0);
    let input_stream = stream
        .GetInputStreamAt(0)
        .map_err(|e| format!("GetInputStreamAt failed: {e}"))?;
    let reader = DataReader::CreateDataReader(&input_stream)
        .map_err(|e| format!("DataReader failed: {e}"))?;
    let loaded = reader
        .LoadAsync(stream_len as u32)
        .map_err(|e| format!("DataReader LoadAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("DataReader join failed: {e}"))?;
    let mut bytes = vec![0u8; loaded as usize];
    reader
        .ReadBytes(&mut bytes)
        .map_err(|e| format!("DataReader ReadBytes failed: {e}"))?;
    let _ = reader.Close();

    Ok((bytes, target_width as f32, target_h as f32))
}

#[cfg(target_os = "windows")]
struct RawOcrLine {
    x: f32,
    y: f32,
    right: f32,
    bottom: f32,
    text: String,
}

#[cfg(target_os = "windows")]
fn render_and_ocr_winrt_page(
    doc: &windows::Data::Pdf::PdfDocument,
    page_index: u32,
    prefer_arabic: bool,
) -> Result<VisualPageData, String> {
    use windows::Graphics::Imaging::{BitmapDecoder, BitmapPixelFormat, BitmapAlphaMode, ExifOrientationMode, ColorManagementMode};
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

    let (png_bytes, page_w, page_h) = render_page_png_bytes(doc, page_index, 1200)?;
    let png_base64 = encode_base64(&png_bytes);

    let mem = InMemoryRandomAccessStream::new().map_err(|e| format!("Stream error: {e}"))?;
    {
        let writer = DataWriter::CreateDataWriter(&mem).map_err(|e| format!("Writer error: {e}"))?;
        writer.WriteBytes(&png_bytes).map_err(|e| format!("WriteBytes error: {e}"))?;
        writer.StoreAsync().map_err(|e| format!("StoreAsync error: {e}"))?.join().map_err(|e| format!("Store join: {e}"))?;
        writer.FlushAsync().map_err(|e| format!("FlushAsync error: {e}"))?.join().map_err(|e| format!("Flush join: {e}"))?;
        let _ = writer.DetachStream();
    }
    let _ = mem.Seek(0);

    let decoder = BitmapDecoder::CreateAsync(&mem)
        .map_err(|e| format!("BitmapDecoder failed: {e}"))?
        .join()
        .map_err(|e| format!("BitmapDecoder join failed: {e}"))?;
    let bitmap = decoder
        .GetSoftwareBitmapAsync()
        .map_err(|e| format!("GetSoftwareBitmapAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("GetSoftwareBitmapAsync join failed: {e}"))?;

    let bmp_w = decoder.PixelWidth().unwrap_or(page_w as u32).max(1);
    let bmp_h = decoder.PixelHeight().unwrap_or(page_h as u32).max(1);

    let bgra_pixels: Vec<u8> = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &windows::Graphics::Imaging::BitmapTransform::new().unwrap(),
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .ok()
        .and_then(|op| op.join().ok())
        .and_then(|pd| pd.DetachPixelData().ok())
        .map(|arr| arr.as_slice().to_vec())
        .unwrap_or_default();

    let engine = create_ocr_engine(prefer_arabic)?;
    let ocr = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| format!("RecognizeAsync failed: {e}"))?
        .join()
        .map_err(|e| format!("RecognizeAsync join failed: {e}"))?;

    let mut raw_lines = Vec::new();
    if let Ok(lines) = ocr.Lines() {
        let lcount = lines.Size().unwrap_or(0);
        for li in 0..lcount {
            let Ok(line) = lines.GetAt(li) else { continue };
            let text = line.Text().map(|s| s.to_string()).unwrap_or_default();
            let trimmed = text.trim().to_string();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(words) = line.Words() else { continue };
            let wcount = words.Size().unwrap_or(0);
            if wcount == 0 {
                continue;
            }
            let mut min_x = f32::MAX;
            let mut min_y = f32::MAX;
            let mut max_r = f32::MIN;
            let mut max_b = f32::MIN;
            for wi in 0..wcount {
                if let Ok(w) = words.GetAt(wi) {
                    if let Ok(r) = w.BoundingRect() {
                        min_x = min_x.min(r.X);
                        min_y = min_y.min(r.Y);
                        max_r = max_r.max(r.X + r.Width);
                        max_b = max_b.max(r.Y + r.Height);
                    }
                }
            }
            if min_x < max_r && min_y < max_b {
                raw_lines.push(RawOcrLine {
                    x: min_x,
                    y: min_y,
                    right: max_r,
                    bottom: max_b,
                    text: trimmed,
                });
            }
        }
    }

    let blocks = group_ocr_lines_into_blocks(raw_lines, bmp_w, bmp_h, &bgra_pixels);
    Ok(VisualPageData {
        width: bmp_w as f32,
        height: bmp_h as f32,
        png_base64,
        blocks,
    })
}

#[cfg(target_os = "windows")]
fn ocr_winrt_page_text_only(
    doc: &windows::Data::Pdf::PdfDocument,
    page_index: u32,
    prefer_arabic: bool,
) -> Result<String, String> {
    let data = render_and_ocr_winrt_page(doc, page_index, prefer_arabic)?;
    Ok(data
        .blocks
        .iter()
        .map(|b| b.original.as_str())
        .collect::<Vec<_>>()
        .join("\n\n"))
}

#[cfg(target_os = "windows")]
fn is_bullet_or_numbered_start(text: &str) -> bool {
    let t = text.trim_start();
    if t.starts_with('•')
        || t.starts_with('▪')
        || t.starts_with('■')
        || t.starts_with('□')
        || t.starts_with('◦')
        || t.starts_with("- ")
        || t.starts_with("* ")
    {
        return true;
    }
    let bytes = t.as_bytes();
    if bytes.len() >= 3 && bytes[0].is_ascii_digit() && (bytes[1] == b'.' || bytes[1] == b')') {
        return true;
    }
    false
}

#[cfg(target_os = "windows")]
fn sample_border_bg_color(
    pixels: &[u8],
    img_w: u32,
    img_h: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
) -> (String, String) {
    if pixels.len() < (img_w as usize) * (img_h as usize) * 4 {
        return ("#FFFFFF".into(), "#1F2933".into());
    }
    let mut rs = Vec::new();
    let mut gs = Vec::new();
    let mut bs = Vec::new();

    let cx0 = x0.clamp(0, img_w as i32 - 1);
    let cy0 = y0.clamp(0, img_h as i32 - 1);
    let cx1 = x1.clamp(cx0, img_w as i32 - 1);
    let cy1 = y1.clamp(cy0, img_h as i32 - 1);

    let step_x = ((cx1 - cx0) / 10).max(1);
    let step_y = ((cy1 - cy0) / 6).max(1);

    let mut push_px = |px: i32, py: i32| {
        let idx = ((py as usize) * (img_w as usize) + (px as usize)) * 4;
        if idx + 3 < pixels.len() {
            bs.push(pixels[idx]);
            gs.push(pixels[idx + 1]);
            rs.push(pixels[idx + 2]);
        }
    };

    let mut x = cx0;
    while x <= cx1 {
        push_px(x, cy0);
        push_px(x, cy1);
        x += step_x;
    }
    let mut y = cy0;
    while y <= cy1 {
        push_px(cx0, y);
        push_px(cx1, y);
        y += step_y;
    }

    if rs.is_empty() {
        return ("#FFFFFF".into(), "#1F2933".into());
    }
    rs.sort_unstable();
    gs.sort_unstable();
    bs.sort_unstable();
    let r = rs[rs.len() / 2];
    let g = gs[gs.len() / 2];
    let b = bs[bs.len() / 2];
    let bg_hex = format!("#{r:02X}{g:02X}{b:02X}");
    let lum = 0.2126 * (r as f32) + 0.7152 * (g as f32) + 0.0722 * (b as f32);
    let text_hex = if lum < 135.0 { "#F8FAFC" } else { "#111827" };
    (bg_hex, text_hex.into())
}

#[cfg(target_os = "windows")]
fn group_ocr_lines_into_blocks(
    mut lines: Vec<RawOcrLine>,
    img_w: u32,
    img_h: u32,
    bgra_pixels: &[u8],
) -> Vec<PageLayoutBlock> {
    if lines.is_empty() {
        return Vec::new();
    }
    lines.sort_by(|a, b| a.y.total_cmp(&b.y).then_with(|| a.x.total_cmp(&b.x)));

    let mut heights: Vec<f32> = lines.iter().map(|l| (l.bottom - l.y).max(6.0)).collect();
    heights.sort_by(|a, b| a.total_cmp(b));
    let median_h = heights[heights.len() / 2].max(8.0);
    let wf = img_w as f32;
    let hf = img_h as f32;

    struct AccBlock {
        x: f32,
        y: f32,
        right: f32,
        bottom: f32,
        line_h_sum: f32,
        line_count: usize,
        lines: Vec<String>,
    }

    let mut groups: Vec<AccBlock> = Vec::new();
    for line in lines {
        let lh = (line.bottom - line.y).max(6.0);
        let new_bullet = is_bullet_or_numbered_start(&line.text);
        let mut merged = false;

        if !new_bullet {
            for g in groups.iter_mut().rev().take(3) {
                let g_avg_h = g.line_h_sum / (g.line_count as f32);
                let v_gap = line.y - g.bottom;
                let h_ratio = (lh / g_avg_h).max(g_avg_h / lh);
                let overlap_l = line.x.max(g.x);
                let overlap_r = line.right.min(g.right);
                let overlap = (overlap_r - overlap_l).max(0.0);
                let min_w = (line.right - line.x).min(g.right - g.x).max(1.0);
                let close_margin =
                    (line.x - g.x).abs() <= wf * 0.08 || (line.right - g.right).abs() <= wf * 0.08;
                let close_v = v_gap >= -g_avg_h * 0.35 && v_gap <= g_avg_h * 1.15;

                // Keep pure short date/number fragments joined cleanly if on same row/tight gap
                if close_v && h_ratio <= 1.28 && (overlap / min_w > 0.25 || close_margin) {
                    g.x = g.x.min(line.x);
                    g.y = g.y.min(line.y);
                    g.right = g.right.max(line.right);
                    g.bottom = g.bottom.max(line.bottom);
                    g.line_h_sum += lh;
                    g.line_count += 1;
                    g.lines.push(line.text.clone());
                    merged = true;
                    break;
                }
            }
        }

        if !merged {
            groups.push(AccBlock {
                x: line.x,
                y: line.y,
                right: line.right,
                bottom: line.bottom,
                line_h_sum: lh,
                line_count: 1,
                lines: vec![line.text],
            });
        }
    }

    groups
        .into_iter()
        .enumerate()
        .map(|(idx, g)| {
            let pad_x = wf * 0.004;
            let pad_y = hf * 0.004;
            let bx0 = (g.x - pad_x).max(0.0);
            let by0 = (g.y - pad_y).max(0.0);
            let bx1 = (g.right + pad_x).min(wf);
            let by1 = (g.bottom + pad_y).min(hf);
            let (bg_hex, text_hex) = sample_border_bg_color(
                bgra_pixels,
                img_w,
                img_h,
                (bx0 - 3.0) as i32,
                (by0 - 3.0) as i32,
                (bx1 + 3.0) as i32,
                (by1 + 3.0) as i32,
            );
            let avg_lh = g.line_h_sum / (g.line_count as f32);
            let font_scale = (avg_lh / median_h).clamp(0.75, 2.2);
            let is_heading = avg_lh >= median_h * 1.25 && g.line_count <= 2;
            PageLayoutBlock {
                id: idx,
                x_pct: (bx0 / wf) * 100.0,
                y_pct: (by0 / hf) * 100.0,
                w_pct: ((bx1 - bx0) / wf) * 100.0,
                h_pct: ((by1 - by0) / hf) * 100.0,
                original: g.lines.join(" "),
                translated: String::new(),
                bg_hex,
                text_hex,
                font_scale,
                is_heading,
            }
        })
        .collect()
}

/// Renders a single PDF page natively via `Windows.Data.Pdf` and extracts text
/// via `Windows.Media.Ocr` completely offline.
#[cfg(target_os = "windows")]
pub fn ocr_pdf_page(path: &Path, page_index: u32) -> Result<String, String> {
    let doc = load_winrt_pdf_document(path)?;
    ocr_winrt_page_text_only(&doc, page_index, false)
}

#[cfg(not(target_os = "windows"))]
pub fn ocr_pdf_page(_path: &Path, _page_index: u32) -> Result<String, String> {
    Err("Native PDF OCR is only available on Windows".into())
}

fn has_translatable_chars(s: &str) -> bool {
    s.chars().any(|c| {
        c.is_ascii_alphabetic()
            || ('\u{0600}'..='\u{06FF}').contains(&c)
            || ('\u{0750}'..='\u{077F}').contains(&c)
    })
}

fn pick_opposite_target(source_lang: &str, requested_target: &str) -> String {
    if requested_target == "auto" || requested_target == source_lang {
        if source_lang == "ar" {
            "en".to_string()
        } else {
            "ar".to_string()
        }
    } else if requested_target == "en" {
        "en".to_string()
    } else {
        "ar".to_string()
    }
}

fn parse_marked_blocks(raw: &str, expected_ids: &[usize]) -> std::collections::HashMap<usize, String> {
    let mut map = std::collections::HashMap::new();
    let mut cur_id: Option<usize> = None;
    let mut cur_buf = String::new();

    let flush = |id_opt: &mut Option<usize>,
                 buf: &mut String,
                 out: &mut std::collections::HashMap<usize, String>| {
        if let Some(id) = id_opt.take() {
            let trimmed = buf.trim().to_string();
            if !trimmed.is_empty() {
                out.insert(id, trimmed);
            }
        }
        buf.clear();
    };

    for line in raw.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("[[B") {
            if let Some((num_s, after)) = rest.split_once("]]") {
                if let Ok(parsed_id) = num_s.trim().parse::<usize>() {
                    if expected_ids.contains(&parsed_id) {
                        flush(&mut cur_id, &mut cur_buf, &mut map);
                        cur_id = Some(parsed_id);
                        let after_t = after.trim();
                        if !after_t.is_empty() {
                            cur_buf.push_str(after_t);
                        }
                        continue;
                    }
                }
            }
        }
        if cur_id.is_some() {
            if !cur_buf.is_empty() {
                cur_buf.push(' ');
            }
            cur_buf.push_str(line.trim());
        }
    }
    flush(&mut cur_id, &mut cur_buf, &mut map);
    map
}

/// Fast batch translation for a single document page preserving every visual `PageLayoutBlock`.
pub fn translate_document_page(
    db: &Database,
    mut segment: DocumentSegment,
    requested_target: &str,
) -> Result<DocumentSegment, String> {
    if segment.layout_blocks.is_empty() {
        if segment.original.trim().is_empty() {
            return Ok(segment);
        }
        let src = translator::detect_language(&segment.original);
        let target = pick_opposite_target(src, requested_target);
        let resp = translator::translate_text(
            db,
            &TranslateRequest {
                text: segment.original.clone(),
                source_lang: Some(src.to_string()),
                target_lang: Some(target),
                source_type: Some("doc".into()),
                tier_override: None,
                use_code_shield: Some(true),
            },
        )?;
        segment.translated = resp.translated_text;
        return Ok(segment);
    }

    let combined_orig = segment
        .layout_blocks
        .iter()
        .map(|b| b.original.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let src_lang = translator::detect_language(&combined_orig);
    let target_lang = pick_opposite_target(src_lang, requested_target);

    // Pre-fill non-translatable blocks (pure numbers/dates/symbols) verbatim in 0ms
    let mut pending_indices = Vec::new();
    for (i, b) in segment.layout_blocks.iter_mut().enumerate() {
        if !has_translatable_chars(&b.original) {
            b.translated = b.original.clone();
        } else {
            pending_indices.push(i);
        }
    }

    if llama_engine::is_available() && !pending_indices.is_empty() {
        // Batch blocks into <= 900 char chunks using explicit [[B{id}]] markers
        let mut batch: Vec<(usize, usize)> = Vec::new(); // (vec_idx, block_id)
        let mut batch_len = 0usize;

        let flush_batch = |batch: &mut Vec<(usize, usize)>,
                           blocks: &mut [PageLayoutBlock],
                           src: &str,
                           tgt: &str| {
            if batch.is_empty() {
                return;
            }
            let prompt_lines: Vec<String> = batch
                .iter()
                .map(|&(vi, bid)| format!("[[B{bid}]] {}", blocks[vi].original))
                .collect();
            let ids: Vec<usize> = batch.iter().map(|&(_, bid)| bid).collect();
            if let Ok(raw) = llama_engine::translate_marked_batch(&prompt_lines.join("\n"), src, tgt)
            {
                let parsed = parse_marked_blocks(&raw, &ids);
                for &(vi, bid) in batch.iter() {
                    if let Some(tr) = parsed.get(&bid) {
                        blocks[vi].translated = tr.clone();
                    }
                }
            }
            batch.clear();
        };

        for idx in pending_indices.iter().copied() {
            let b_len = segment.layout_blocks[idx].original.chars().count() + 12;
            if !batch.is_empty() && batch_len + b_len > 900 {
                flush_batch(&mut batch, &mut segment.layout_blocks, src_lang, &target_lang);
                batch_len = 0;
            }
            batch.push((idx, segment.layout_blocks[idx].id));
            batch_len += b_len;
        }
        flush_batch(&mut batch, &mut segment.layout_blocks, src_lang, &target_lang);
    }

    // Fallback per block for any missed marker or when running without llama_engine
    for idx in pending_indices {
        if segment.layout_blocks[idx].translated.trim().is_empty() {
            let orig = segment.layout_blocks[idx].original.clone();
            if let Ok(resp) = translator::translate_text(
                db,
                &TranslateRequest {
                    text: orig.clone(),
                    source_lang: Some(src_lang.to_string()),
                    target_lang: Some(target_lang.clone()),
                    source_type: Some("doc".into()),
                    tier_override: None,
                    use_code_shield: Some(true),
                },
            ) {
                segment.layout_blocks[idx].translated = resp.translated_text;
            } else {
                segment.layout_blocks[idx].translated = orig;
            }
        }
    }

    segment.translated = segment
        .layout_blocks
        .iter()
        .map(|b| {
            if b.translated.trim().is_empty() {
                b.original.as_str()
            } else {
                b.translated.as_str()
            }
        })
        .collect::<Vec<_>>()
        .join("\n\n");

    Ok(segment)
}

pub fn translate_document(
    db: &Database,
    path_str: &str,
    target_lang: &str,
) -> Result<DocumentPreview, String> {
    let mut preview = extract_document_segments(path_str)?;
    let mut new_segs = Vec::with_capacity(preview.segments.len());
    for seg in preview.segments {
        new_segs.push(translate_document_page(db, seg, target_lang)?);
    }
    preview.segments = new_segs;
    Ok(preview)
}

fn dir_for_text(text: &str) -> &'static str {
    if translator::detect_language(text) == "ar" {
        "rtl"
    } else {
        "ltr"
    }
}

/// Rich Alternating Full-Page Dual Export:
///   - Bilingual HTML/PDF: Page N Original (embedded exact PDF PNG when available!)
///     followed on the NEXT full A4 page by Page N Translation (visual overlay
///     preserving original colors, headers, diagrams, and slide structure!).
///   - Bilingual DOCX: Alternating full pages (Page N Original -> page break -> Page N Translated).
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
                let tr_src = if seg.translated.trim().is_empty() {
                    &seg.original
                } else {
                    &seg.translated
                };
                let orig_dir = dir_for_text(&seg.original);
                let tr_dir = dir_for_text(tr_src);
                let has_img = seg
                    .page_image_base64
                    .as_ref()
                    .map(|s| !s.is_empty())
                    .unwrap_or(false);
                let aspect = match (seg.page_width, seg.page_height) {
                    (Some(w), Some(h)) if w > 0.0 && h > 0.0 => format!("{w:.1} / {h:.1}"),
                    _ => "16 / 9".to_string(),
                };

                // 1) Original Full Page
                if bilingual {
                    let orig_inner = if has_img {
                        let b64 = seg.page_image_base64.as_deref().unwrap_or("");
                        format!(
                            r#"<div class="visual-page" style="aspect-ratio: {aspect};"><img class="page-bg" src="data:image/png;base64,{b64}" alt="Original page {idx}"/></div>"#,
                            idx = seg.index
                        )
                    } else {
                        format!(
                            r#"<div class="text-page" dir="{orig_dir}">{}</div>"#,
                            format_text_as_html(&seg.original)
                        )
                    };
                    body.push_str(&format!(
                        r#"<section class="page-sheet original-sheet">
  <div class="page-badge">الأصل / Original — صفحة {idx}</div>
  {orig_inner}
</section>"#,
                        idx = seg.index
                    ));
                }

                // 2) Translated Full Page (immediately next page, preserving background + colors!)
                let tr_badge = if tr_dir == "rtl" {
                    format!("الترجمة العربية — صفحة {}", seg.index)
                } else {
                    format!("English Translation — Page {}", seg.index)
                };
                let tr_inner = if has_img && !seg.layout_blocks.is_empty() {
                    let b64 = seg.page_image_base64.as_deref().unwrap_or("");
                    let mut overlays = String::new();
                    for b in &seg.layout_blocks {
                        let txt = if b.translated.trim().is_empty() {
                            &b.original
                        } else {
                            &b.translated
                        };
                        let b_dir = dir_for_text(txt);
                        let fw = if b.is_heading { "700" } else { "400" };
                        let fs_cqw = (b.font_scale * 1.35).clamp(0.95, 2.8);
                        overlays.push_str(&format!(
                            r#"<div class="tr-block" dir="{b_dir}" style="left:{x:.2}%;top:{y:.2}%;width:{w:.2}%;height:{h:.2}%;background:{bg};color:{fg};font-weight:{fw};font-size:{fs_cqw:.2}cqw;">{content}</div>"#,
                            x = b.x_pct,
                            y = b.y_pct,
                            w = b.w_pct,
                            h = b.h_pct,
                            bg = b.bg_hex,
                            fg = b.text_hex,
                            content = escape_xml(txt)
                        ));
                    }
                    format!(
                        r#"<div class="visual-page" style="aspect-ratio: {aspect};"><img class="page-bg" src="data:image/png;base64,{b64}" alt="Translated page {idx}"/>{overlays}</div>"#,
                        idx = seg.index
                    )
                } else {
                    format!(
                        r#"<div class="text-page" dir="{tr_dir}">{}</div>"#,
                        format_text_as_html(tr_src)
                    )
                };

                body.push_str(&format!(
                    r#"<section class="page-sheet translated-sheet" dir="{tr_dir}">
  <div class="page-badge tr-badge">{tr_badge}</div>
  {tr_inner}
</section>"#
                ));
            }

            let html = format!(
                r#"<!DOCTYPE html>
<html lang="ar">
<head>
<meta charset="UTF-8"/>
<title>Hint Translated Document</title>
<style>
  @page {{ size: A4; margin: 10mm; }}
  * {{ box-sizing: border-box; }}
  body {{
    font-family: 'Segoe UI', 'Noto Sans Arabic', 'IBM Plex Sans Arabic', Tahoma, sans-serif;
    margin: 0; padding: 24px; color: #1F2933; background: #F6F4EF; line-height: 1.65;
  }}
  header {{
    max-width: 1080px; margin: 0 auto 20px; padding: 14px 20px;
    background: #FFFFFF; border: 1px solid #E5E0D5; border-radius: 12px;
    display: flex; align-items: center; justify-content: space-between;
  }}
  header h1 {{ font-size: 18px; margin: 0; color: #2B4C6F; }}
  header span {{ font-size: 12px; color: #3B8070; font-weight: 600; }}
  .page-sheet {{
    max-width: 1080px; margin: 0 auto 22px; padding: 18px;
    background: #FFFFFF; border: 1px solid #E5E0D5; border-radius: 14px;
    box-shadow: 0 2px 10px rgba(31,41,51,0.05);
    break-inside: avoid; page-break-after: always;
  }}
  .page-sheet:last-child {{ page-break-after: auto; }}
  .page-badge {{
    display: inline-block; font-size: 11px; font-weight: 700;
    color: #2B4C6F; background: rgba(43,76,111,0.09);
    padding: 3px 11px; border-radius: 999px; margin-bottom: 12px;
  }}
  .tr-badge {{ color: #3B8070; background: rgba(59,128,112,0.12); }}
  .visual-page {{
    position: relative; width: 100%; overflow: hidden;
    border-radius: 8px; border: 1px solid #E5E0D5; container-type: inline-size;
    background: #FFFFFF;
  }}
  .page-bg {{ display: block; width: 100%; height: 100%; object-fit: contain; }}
  .tr-block {{
    position: absolute; overflow: hidden; line-height: 1.28;
    padding: 2px 4px; border-radius: 3px; word-break: break-word;
    display: flex; align-items: flex-start;
  }}
  .text-page {{ padding: 12px 16px; font-size: 15px; line-height: 1.75; }}
  .text-page p {{ margin: 0 0 10px; }}
  h3.doc-h {{ margin: 10px 0 8px; font-size: 17px; color: #2B4C6F; }}
  pre {{ background: #1F2630; color: #ECE8E1; padding: 12px; border-radius: 8px; overflow-x: auto; direction: ltr; }}
  code {{ font-family: 'JetBrains Mono', Consolas, monospace; font-size: 0.9em; }}
  @media print {{
    body {{ background: #FFFFFF; padding: 0; }}
    header {{ display: none; }}
    .page-sheet {{ box-shadow: none; border: none; padding: 0; margin: 0; }}
  }}
</style>
</head>
<body>
<header>
  <h1>Hint — مستند مترجم بنفس تنسيق المصدر</h1>
  <span>Offline Visual Translation • Print to PDF</span>
</header>
{body}
</body>
</html>"#
            );
            std::fs::write(dest_path, html).map_err(|e| e.to_string())?;
        }
        "docx" => {
            // Alternating full pages in DOCX (Page N Original -> page break -> Page N Translation)
            let file = File::create(dest_path).map_err(|e| e.to_string())?;
            let mut zip = ZipWriter::new(file);
            let opts = SimpleFileOptions::default();

            let mut body_xml = String::new();
            body_xml.push_str(
                r#"<w:p><w:pPr><w:pStyle w:val="Title"/><w:bidi/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Segoe UI" w:hAnsi="Segoe UI" w:cs="Noto Sans Arabic"/><w:color w:val="2B4C6F"/><w:b/><w:sz w:val="36"/><w:rtl/></w:rPr><w:t>Hint — مستند مترجم</w:t></w:r></w:p>"#,
            );

            for (pos, seg) in segments.iter().enumerate() {
                let tr_text = if seg.translated.trim().is_empty() {
                    &seg.original
                } else {
                    &seg.translated
                };
                let orig_rtl = dir_for_text(&seg.original) == "rtl";
                let tr_rtl = dir_for_text(tr_text) == "rtl";

                if bilingual {
                    let orig_label = format!("الأصل / Original — صفحة {}", seg.index);
                    body_xml.push_str(&format!(
                        r#"<w:p><w:pPr><w:spacing w:before="140" w:after="100"/><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="4" w:color="E5E0D5"/></w:pBdr></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Segoe UI" w:hAnsi="Segoe UI" w:cs="Noto Sans Arabic"/><w:color w:val="2B4C6F"/><w:b/><w:sz w:val="22"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
                        escape_xml(&orig_label)
                    ));
                    body_xml.push_str(&text_to_docx_paragraphs(&seg.original, orig_rtl, "3E4C59"));
                    body_xml.push_str(r#"<w:p><w:r><w:br w:type="page"/></w:r></w:p>"#);
                }

                let tr_label = if tr_rtl {
                    format!("الترجمة العربية — صفحة {}", seg.index)
                } else {
                    format!("English Translation — Page {}", seg.index)
                };
                body_xml.push_str(&format!(
                    r#"<w:p><w:pPr><w:spacing w:before="140" w:after="100"/><w:pBdr><w:bottom w:val="single" w:sz="6" w:space="4" w:color="E5E0D5"/></w:pBdr></w:pPr><w:r><w:rPr><w:rFonts w:ascii="Segoe UI" w:hAnsi="Segoe UI" w:cs="Noto Sans Arabic"/><w:color w:val="3B8070"/><w:b/><w:sz w:val="22"/></w:rPr><w:t>{}</w:t></w:r></w:p>"#,
                    escape_xml(&tr_label)
                ));
                body_xml.push_str(&text_to_docx_paragraphs(tr_text, tr_rtl, "1F2933"));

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
                let tr = if seg.translated.trim().is_empty() {
                    &seg.original
                } else {
                    &seg.translated
                };
                let tr_dir = dir_for_text(tr);
                out.push_str(&format!("## Page {}\n\n", seg.index));
                if bilingual && !seg.original.trim().is_empty() {
                    let quoted = seg.original.replace('\n', "\n> ");
                    out.push_str(&format!("> {quoted}\n\n"));
                }
                out.push_str(&format!("<div dir=\"{tr_dir}\">{tr}</div>\n\n---\n\n"));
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
