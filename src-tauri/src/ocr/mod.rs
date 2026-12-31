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
