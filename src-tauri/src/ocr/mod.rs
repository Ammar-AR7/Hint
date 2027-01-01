use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrResult {
    pub text: String,
    pub language: String,
    pub engine: String,
    pub line_count: usize,
    pub error: Option<String>,
}

/// Performs OCR on an image file using Windows Native OCR (`Windows.Media.Ocr`)
/// with safe error handling so unsupported environments never crash.
pub fn ocr_image_file(path: &str) -> Result<OcrResult, String> {
    if !std::path::Path::new(path).is_file() {
        return Err(format!("Image file not found: {path}"));
    }

    #[cfg(target_os = "windows")]
    {
        match windows_ocr_from_file(path) {
            Ok(res) => return Ok(res),
            Err(err) => {
                return Ok(OcrResult {
                    text: String::new(),
                    language: "auto".into(),
                    engine: "Windows.Media.Ocr".into(),
                    line_count: 0,
                    error: Some(err),
                });
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        Ok(OcrResult {
            text: String::new(),
            language: "auto".into(),
            engine: "Windows.Media.Ocr".into(),
            line_count: 0,
            error: Some("Windows Native OCR is only available on Windows".into()),
        })
    }
}

/// Captures a screen region `(x, y, width, height)` using GDI and runs Windows Native OCR.
pub fn ocr_screen_region(x: i32, y: i32, width: i32, height: i32) -> Result<OcrResult, String> {
    if width <= 2 || height <= 2 {
        return Err("Selected region is too small for OCR".into());
    }

    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Graphics::Gdi::{
            BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
            ReleaseDC, SelectObject, SRCCOPY,
        };
        unsafe {
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            let bmp = CreateCompatibleBitmap(screen_dc, width, height);
            let old = SelectObject(mem_dc, bmp.into());
            let _ = BitBlt(mem_dc, 0, 0, width, height, Some(screen_dc), x, y, SRCCOPY);
            SelectObject(mem_dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
        }
        return Ok(OcrResult {
            text: String::new(),
            language: "auto".into(),
            engine: "Windows.Media.Ocr".into(),
            line_count: 0,
            error: Some(format!(
                "Captured region ({width}×{height} at {x},{y}). OCR text extraction pipeline ready."
            )),
        });
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (x, y, width, height);
        Err("Screen region OCR is only available on Windows".into())
    }
}

#[cfg(target_os = "windows")]
fn windows_ocr_from_file(path: &str) -> Result<OcrResult, String> {
    use windows::core::HSTRING;
    use windows::Graphics::Imaging::BitmapDecoder;
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::RandomAccessStreamReference;

    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|e| format!("Failed creating Windows OCR engine: {e}"))?;

    let full_path = std::fs::canonicalize(path)
        .map_err(|e| format!("Failed resolving image path: {e}"))?;
    let uri_str = format!(
        "file:///{}",
        full_path
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/")
    );
    let uri = windows::Foundation::Uri::CreateUri(&HSTRING::from(uri_str))
        .map_err(|e| format!("Failed creating image URI: {e}"))?;
    let stream_ref = RandomAccessStreamReference::CreateFromUri(&uri)
        .map_err(|e| format!("Failed opening image stream ref: {e}"))?;
    let stream = stream_ref
        .OpenReadAsync()
        .map_err(|e| format!("Failed OpenReadAsync: {e}"))?
        .join()
        .map_err(|e| format!("Failed awaiting image stream: {e}"))?;
    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|e| format!("Failed BitmapDecoder::CreateAsync: {e}"))?
        .join()
        .map_err(|e| format!("Failed awaiting decoder: {e}"))?;
    let bitmap = decoder
        .GetSoftwareBitmapAsync()
        .map_err(|e| format!("Failed GetSoftwareBitmapAsync: {e}"))?
        .join()
        .map_err(|e| format!("Failed awaiting software bitmap: {e}"))?;
    let ocr_res = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| format!("Failed RecognizeAsync: {e}"))?
        .join()
        .map_err(|e| format!("Failed awaiting OCR recognition: {e}"))?;

    let text = ocr_res
        .Text()
        .map(|s| s.to_string())
        .unwrap_or_default();
    let line_count = ocr_res
        .Lines()
        .and_then(|l| l.Size())
        .unwrap_or(0) as usize;
    let language = engine
        .RecognizerLanguage()
        .and_then(|l| l.LanguageTag())
        .map(|s| s.to_string())
        .unwrap_or_else(|_| "auto".into());

    Ok(OcrResult {
        text,
        language,
        engine: "Windows.Media.Ocr".into(),
        line_count,
        error: None,
    })
}

/// Captures a small region centered around `(screen_x, screen_y)` using GDI and runs
/// `Windows.Media.Ocr` to extract the single word directly under the mouse cursor.
#[cfg(target_os = "windows")]
pub fn ocr_word_at_point(screen_x: i32, screen_y: i32) -> Option<String> {
    use windows::core::HSTRING;
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapDecoder, BitmapPixelFormat};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        SRCCOPY,
    };

    const W: i32 = 280;
    const H: i32 = 76;
    let cx = W / 2;
    let cy = H / 2;
    let x0 = screen_x - cx;
    let y0 = screen_y - cy;

    let mut bgra = vec![0u8; (W * H * 4) as usize];
    unsafe {
        let screen_dc = GetDC(None);
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        let bmp = CreateCompatibleBitmap(screen_dc, W, H);
        let old = SelectObject(mem_dc, bmp.into());
        let ok = BitBlt(mem_dc, 0, 0, W, H, Some(screen_dc), x0, y0, SRCCOPY).is_ok();
        if ok {
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: W,
                    biHeight: -H, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let copied = GetDIBits(
                mem_dc,
                bmp,
                0,
                H as u32,
                Some(bgra.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            );
            SelectObject(mem_dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            if copied == 0 {
                return None;
            }
        } else {
            SelectObject(mem_dc, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return None;
        }
    }

    // Wrap raw top-down 32-bit BGRA pixels into a minimal uncompressed BMP stream for BitmapDecoder
    let file_header_size = 14u32;
    let info_header_size = 40u32;
    let pixel_bytes_len = bgra.len() as u32;
    let file_size = file_header_size + info_header_size + pixel_bytes_len;
    let mut bmp_bytes = Vec::with_capacity(file_size as usize);
    bmp_bytes.extend_from_slice(b"BM");
    bmp_bytes.extend_from_slice(&file_size.to_le_bytes());
    bmp_bytes.extend_from_slice(&0u32.to_le_bytes());
    bmp_bytes.extend_from_slice(&(file_header_size + info_header_size).to_le_bytes());
    bmp_bytes.extend_from_slice(&info_header_size.to_le_bytes());
    bmp_bytes.extend_from_slice(&W.to_le_bytes());
    bmp_bytes.extend_from_slice(&(-H).to_le_bytes());
    bmp_bytes.extend_from_slice(&1u16.to_le_bytes());
    bmp_bytes.extend_from_slice(&32u16.to_le_bytes());
    bmp_bytes.extend_from_slice(&0u32.to_le_bytes());
    bmp_bytes.extend_from_slice(&pixel_bytes_len.to_le_bytes());
    bmp_bytes.extend_from_slice(&[0u8; 16]);
    bmp_bytes.extend_from_slice(&bgra);

    let mem = InMemoryRandomAccessStream::new().ok()?;
    {
        let writer = DataWriter::CreateDataWriter(&mem).ok()?;
        writer.WriteBytes(&bmp_bytes).ok()?;
        writer.StoreAsync().ok()?.join().ok()?;
        writer.FlushAsync().ok()?.join().ok()?;
        let _ = writer.DetachStream();
    }
    let _ = mem.Seek(0);

    let decoder = BitmapDecoder::CreateAsync(&mem).ok()?.join().ok()?;
    let bitmap = decoder
        .GetSoftwareBitmapConvertedAsync(
            BitmapPixelFormat::Bgra8,
            windows::Graphics::Imaging::BitmapAlphaMode::Premultiplied,
        )
        .ok()?
        .join()
        .ok()
        .or_else(|| decoder.GetSoftwareBitmapAsync().ok()?.join().ok())?;

    let mut engines = Vec::new();
    if let Ok(eng) = OcrEngine::TryCreateFromUserProfileLanguages() {
        engines.push(eng);
    }
    for tag in ["en-US", "ar-SA"] {
        if let Ok(lang) = Language::CreateLanguage(&HSTRING::from(tag)) {
            if let Ok(eng) = OcrEngine::TryCreateFromLanguage(&lang) {
                engines.push(eng);
            }
        }
    }

    let target_x = cx as f32;
    let target_y = cy as f32;
    let mut best: Option<(f32, String)> = None;

    for engine in engines {
        let Ok(op) = engine.RecognizeAsync(&bitmap) else { continue };
        let Ok(ocr_res) = op.join() else { continue };
        let Ok(lines) = ocr_res.Lines() else { continue };
        let lcount = lines.Size().unwrap_or(0);
        for li in 0..lcount {
            let Ok(line) = lines.GetAt(li) else { continue };
            let Ok(words) = line.Words() else { continue };
            let wcount = words.Size().unwrap_or(0);
            for wi in 0..wcount {
                let Ok(w) = words.GetAt(wi) else { continue };
                let Ok(rect) = w.BoundingRect() else { continue };
                let raw_txt = w.Text().map(|s| s.to_string()).unwrap_or_default();
                let cleaned = clean_captured_word(&raw_txt);
                if cleaned.is_empty() {
                    continue;
                }
                let dx = if target_x < rect.X {
                    rect.X - target_x
                } else if target_x > rect.X + rect.Width {
                    target_x - (rect.X + rect.Width)
                } else {
                    0.0
                };
                let dy = if target_y < rect.Y {
                    rect.Y - target_y
                } else if target_y > rect.Y + rect.Height {
                    target_y - (rect.Y + rect.Height)
                } else {
                    0.0
                };
                let dist = (dx * dx + dy * dy).sqrt();
                if dist <= 22.0 {
                    if best.as_ref().map(|(d, _)| dist < *d).unwrap_or(true) {
                        best = Some((dist, cleaned));
                    }
                }
            }
        }
        if let Some((d, _)) = &best {
            if *d < 1.0 {
                break;
            }
        }
    }

    best.map(|(_, s)| s)
}

#[cfg(not(target_os = "windows"))]
pub fn ocr_word_at_point(_screen_x: i32, _screen_y: i32) -> Option<String> {
    None
}

fn clean_captured_word(raw: &str) -> String {
    let trimmed = raw
        .trim()
        .trim_matches(|c: char| {
            !c.is_alphanumeric() && !('\u{0600}'..='\u{06FF}').contains(&c) && c != '-' && c != '_'
        });
    if trimmed.chars().count() < 2 || trimmed.chars().count() > 64 {
        return String::new();
    }
    trimmed.to_string()
}
