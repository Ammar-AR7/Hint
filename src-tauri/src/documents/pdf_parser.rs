use flate2::read::{DeflateDecoder, ZlibDecoder};
use regex::bytes::Regex as BytesRegex;
use std::collections::HashMap;
use std::io::Read;

#[derive(Debug, Clone)]
pub struct PdfPageText {
    pub page_number: usize,
    pub text: String,
    pub needs_ocr: bool,
    pub likely_arabic: bool,
}

/// Detects Arabic subset-CMap / visual-order glyph corruption commonly found in
/// exported Arabic PDFs (e.g. `ةي(مLجلK تLقبLسملK` where Arabic letters are glued
/// to ASCII `K/L/P/Q/S/&/'/(` or words start with `ة`).
pub fn has_corrupted_arabic_cmap(text: &str) -> bool {
    let is_ar = |c: char| {
        let code = c as u32;
        (0x0600..=0x06FF).contains(&code)
            || (0x0750..=0x077F).contains(&code)
            || (0xFB50..=0xFDFF).contains(&code)
            || (0xFE70..=0xFEFF).contains(&code)
    };
    let is_glitch_ascii = |c: char| matches!(c, 'K' | 'L' | 'P' | 'Q' | 'S' | '&' | '\'' | '(' | ')');

    let ar_total = text.chars().filter(|&c| is_ar(c)).count();
    if ar_total < 8 {
        return false;
    }

    let chars: Vec<char> = text.chars().collect();
    let mut mixed_hits = 0usize;
    for i in 0..chars.len() {
        if is_glitch_ascii(chars[i]) {
            let prev_ar = i > 0 && is_ar(chars[i - 1]);
            let next_ar = i + 1 < chars.len() && is_ar(chars[i + 1]);
            if prev_ar && next_ar {
                mixed_hits += 1;
            } else if prev_ar && matches!(chars[i], 'K' | 'L' | 'P' | 'Q' | 'S') {
                mixed_hits += 1;
            } else if next_ar && matches!(chars[i], '&' | 'K' | 'L' | 'P' | 'Q' | 'S') {
                mixed_hits += 1;
            }
        }
    }
    if mixed_hits >= 4 {
        return true;
    }

    let starts_with_ta_marbuta = text
        .split_whitespace()
        .filter(|w| w.chars().count() >= 3 && w.starts_with('ة'))
        .count();
    if starts_with_ta_marbuta >= 3 {
        return true;
    }
    false
}

fn contains_arabic_chars(text: &str) -> bool {
    text.chars().any(|c| {
        let code = c as u32;
        (0x0600..=0x06FF).contains(&code)
            || (0x0750..=0x077F).contains(&code)
            || (0xFB50..=0xFDFF).contains(&code)
            || (0xFE70..=0xFEFF).contains(&code)
    })
}

/// Pure-Rust PDF page text extractor supporting FlateDecode streams, literal
/// strings `(...)`, kerning arrays `[...] TJ`, hex strings `<...>`, UTF-16BE,
/// and basic `/ToUnicode` CMaps. Falls back honestly to `needs_ocr = true`
/// when pages contain scanned images without extractable text.
///
/// Operates directly on raw byte slices (`&[u8]`) via `regex::bytes::Regex`
/// with Unicode mode disabled (`-u`) so match offsets always map 1:1 to `bytes`
/// and binary bytes `>= 0x80` can never cause out-of-bounds panics.
pub fn extract_pdf_pages(bytes: &[u8]) -> Result<Vec<PdfPageText>, String> {
    // Parse indirect objects: `N G obj ... endobj`
    let obj_re =
        BytesRegex::new(r"(?s-u)(\d+)\s+\d+\s+obj\b(.*?)\bendobj").map_err(|e| e.to_string())?;
    let mut objects: HashMap<u32, (usize, usize)> = HashMap::new();
    let mut page_order: Vec<u32> = Vec::new();
    let mut stream_obj_ids: Vec<u32> = Vec::new();

    for cap in obj_re.captures_iter(bytes) {
        let Some(id_m) = cap.get(1) else { continue };
        let Some(body_m) = cap.get(2) else { continue };
        let Some(obj_id) = parse_ascii_u32(id_m.as_bytes()) else {
            continue;
        };
        let start = body_m.start();
        let end = body_m.end();
        objects.insert(obj_id, (start, end));

        let body = &bytes[start..end];
        if (contains_bytes(body, b"/Type /Page") && !contains_bytes(body, b"/Type /Pages"))
            || (contains_bytes(body, b"/Type/Page") && !contains_bytes(body, b"/Type/Pages"))
        {
            page_order.push(obj_id);
        }
        if contains_bytes(body, b"stream") && contains_bytes(body, b"endstream") {
            stream_obj_ids.push(obj_id);
        }
    }

    // Build global ToUnicode mapping table from any CMap streams (best effort)
    let mut cmap: HashMap<u16, String> = HashMap::new();
    for &id in &stream_obj_ids {
        if let Some((s, e)) = objects.get(&id).copied() {
            let dict_header = header_before_stream(&bytes[s..e]);
            if dict_header.contains("CMap") || dict_header.contains("beginbf") {
                if let Some(decoded) = extract_and_decode_stream(&bytes[s..e], &dict_header) {
                    parse_tounicode_cmap(&decoded, &mut cmap);
                }
            } else if let Some(decoded) = extract_and_decode_stream(&bytes[s..e], &dict_header) {
                if decoded
                    .windows(10)
                    .any(|w| w == b"beginbfcha" || w == b"beginbfran")
                {
                    parse_tounicode_cmap(&decoded, &mut cmap);
                }
            }
        }
    }

    let ref_re = BytesRegex::new(r"(?-u)(\d+)\s+\d+\s+R").map_err(|e| e.to_string())?;
    let contents_single_re =
        BytesRegex::new(r"(?-u)/Contents\s+(\d+)\s+\d+\s+R").map_err(|e| e.to_string())?;
    let contents_arr_re =
        BytesRegex::new(r"(?s-u)/Contents\s*\[(.*?)\]").map_err(|e| e.to_string())?;

    // Try walking /Pages /Kids tree first if available for exact reading order
    let ordered_pages = resolve_page_tree_order(bytes, &objects, &ref_re)
        .filter(|v| !v.is_empty())
        .unwrap_or(page_order);

    let mut pages: Vec<PdfPageText> = Vec::new();
    if !ordered_pages.is_empty() {
        for (idx, page_id) in ordered_pages.iter().enumerate() {
            let Some(&(s, e)) = objects.get(page_id) else {
                continue;
            };
            let page_body = &bytes[s..e];
            let mut content_ids = Vec::new();
            if let Some(cap) = contents_arr_re.captures(page_body) {
                for rcap in ref_re.captures_iter(&cap[1]) {
                    if let Some(cid) = parse_ascii_u32(&rcap[1]) {
                        content_ids.push(cid);
                    }
                }
            } else if let Some(cap) = contents_single_re.captures(page_body) {
                if let Some(cid) = parse_ascii_u32(&cap[1]) {
                    content_ids.push(cid);
                }
            }

            let mut page_text = String::new();
            for cid in content_ids {
                if let Some(&(cs, ce)) = objects.get(&cid) {
                    let hdr = header_before_stream(&bytes[cs..ce]);
                    if let Some(decoded) = extract_and_decode_stream(&bytes[cs..ce], &hdr) {
                        let extracted = extract_text_from_content_stream(&decoded, &cmap);
                        if !extracted.trim().is_empty() {
                            if !page_text.is_empty() {
                                page_text.push('\n');
                            }
                            page_text.push_str(extracted.trim());
                        }
                    }
                }
            }

            let cleaned = clean_extracted_text(&page_text);
            let likely_arabic = contains_arabic_chars(&cleaned);
            let needs_ocr = cleaned.chars().filter(|c| c.is_alphanumeric()).count() < 12
                || has_corrupted_arabic_cmap(&cleaned);
            pages.push(PdfPageText {
                page_number: idx + 1,
                text: cleaned,
                needs_ocr,
                likely_arabic,
            });
        }
    }

    // Fallback: if no /Page objects matched cleanly, scan streams directly in order
    if pages.is_empty() {
        let mut pnum = 1;
        for id in stream_obj_ids {
            if let Some(&(s, e)) = objects.get(&id) {
                let hdr = header_before_stream(&bytes[s..e]);
                if hdr.contains("/Subtype /Image")
                    || hdr.contains("/Subtype/Image")
                    || hdr.contains("/FontFile")
                    || hdr.contains("/Metadata")
                {
                    continue;
                }
                if let Some(decoded) = extract_and_decode_stream(&bytes[s..e], &hdr) {
                    let extracted = extract_text_from_content_stream(&decoded, &cmap);
                    let cleaned = clean_extracted_text(&extracted);
                    if cleaned.chars().filter(|c| c.is_alphanumeric()).count() >= 12 {
                        let likely_arabic = contains_arabic_chars(&cleaned);
                        let needs_ocr = has_corrupted_arabic_cmap(&cleaned);
                        pages.push(PdfPageText {
                            page_number: pnum,
                            text: cleaned,
                            needs_ocr,
                            likely_arabic,
                        });
                        pnum += 1;
                    }
                }
            }
        }
    }

    if pages.is_empty() {
        pages.push(PdfPageText {
            page_number: 1,
            text: String::new(),
            needs_ocr: true,
            likely_arabic: false,
        });
    }

    Ok(pages)
}

fn parse_ascii_u32(bytes: &[u8]) -> Option<u32> {
    std::str::from_utf8(bytes).ok()?.parse::<u32>().ok()
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    find_subslice(haystack, needle).is_some()
}

fn resolve_page_tree_order(
    bytes: &[u8],
    objects: &HashMap<u32, (usize, usize)>,
    ref_re: &BytesRegex,
) -> Option<Vec<u32>> {
    let root_re = BytesRegex::new(r"(?-u)/Pages\s+(\d+)\s+\d+\s+R").ok()?;
    let root_id: u32 = parse_ascii_u32(root_re.captures(bytes)?.get(1)?.as_bytes())?;
    let kids_re = BytesRegex::new(r"(?s-u)/Kids\s*\[(.*?)\]").ok()?;

    let mut out = Vec::new();
    let mut visited = std::collections::HashSet::new();
    let mut stack = vec![root_id];

    while let Some(node_id) = stack.pop() {
        if !visited.insert(node_id) {
            continue;
        }
        let Some(&(s, e)) = objects.get(&node_id) else {
            continue;
        };
        let body = &bytes[s..e];
        if let Some(cap) = kids_re.captures(body) {
            let mut kids = Vec::new();
            for rcap in ref_re.captures_iter(&cap[1]) {
                if let Some(kid_id) = parse_ascii_u32(&rcap[1]) {
                    kids.push(kid_id);
                }
            }
            // Push reversed so first kid pops first
            for kid in kids.into_iter().rev() {
                stack.push(kid);
            }
        } else if contains_bytes(body, b"/Type /Page") || contains_bytes(body, b"/Type/Page") {
            out.push(node_id);
        }
    }

    Some(out)
}

fn header_before_stream(obj_slice: &[u8]) -> String {
    if let Some(pos) = find_subslice(obj_slice, b"stream") {
        String::from_utf8_lossy(&obj_slice[..pos]).into_owned()
    } else {
        String::from_utf8_lossy(obj_slice).into_owned()
    }
}

fn extract_and_decode_stream(obj_slice: &[u8], dict_header: &str) -> Option<Vec<u8>> {
    let stream_pos = find_subslice(obj_slice, b"stream")?;
    let mut data_start = stream_pos + 6;
    if data_start < obj_slice.len() && obj_slice[data_start] == b'\r' {
        data_start += 1;
    }
    if data_start < obj_slice.len() && obj_slice[data_start] == b'\n' {
        data_start += 1;
    }
    let rel_end = find_subslice(&obj_slice[data_start..], b"endstream")?;
    let mut raw_data = &obj_slice[data_start..data_start + rel_end];
    while raw_data.ends_with(b"\r") || raw_data.ends_with(b"\n") {
        raw_data = &raw_data[..raw_data.len() - 1];
    }

    if dict_header.contains("FlateDecode") {
        let mut out = Vec::new();
        if ZlibDecoder::new(raw_data).read_to_end(&mut out).is_ok() && !out.is_empty() {
            return Some(out);
        }
        out.clear();
        if DeflateDecoder::new(raw_data).read_to_end(&mut out).is_ok() && !out.is_empty() {
            return Some(out);
        }
        None
    } else if dict_header.contains("ASCIIHexDecode") {
        Some(decode_hex_bytes(raw_data))
    } else {
        Some(raw_data.to_vec())
    }
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn parse_tounicode_cmap(cmap_bytes: &[u8], map: &mut HashMap<u16, String>) {
    let bfchar_re = BytesRegex::new(r"(?s-u)beginbfchar(.*?)endbfchar").ok();
    let pair_re = BytesRegex::new(r"(?-u)<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>").ok();
    if let (Some(sec_re), Some(p_re)) = (bfchar_re, pair_re) {
        for sec in sec_re.captures_iter(cmap_bytes) {
            for p in p_re.captures_iter(&sec[1]) {
                if let Some(code_str) = std::str::from_utf8(&p[1]).ok() {
                    if let Ok(code) = u16::from_str_radix(code_str, 16) {
                        if let Some(dst_str) = std::str::from_utf8(&p[2]).ok() {
                            let target = decode_utf16be_hex(dst_str);
                            if !target.is_empty() {
                                map.entry(code).or_insert(target);
                            }
                        }
                    }
                }
            }
        }
    }

    let bfrange_re = BytesRegex::new(r"(?s-u)beginbfrange(.*?)endbfrange").ok();
    let range_re =
        BytesRegex::new(r"(?-u)<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>").ok();
    if let (Some(sec_re), Some(r_re)) = (bfrange_re, range_re) {
        for sec in sec_re.captures_iter(cmap_bytes) {
            for r in r_re.captures_iter(&sec[1]) {
                let (Some(s1), Some(s2), Some(s3)) = (
                    std::str::from_utf8(&r[1]).ok(),
                    std::str::from_utf8(&r[2]).ok(),
                    std::str::from_utf8(&r[3]).ok(),
                ) else {
                    continue;
                };
                if let (Ok(start), Ok(end), Ok(dst)) = (
                    u16::from_str_radix(s1, 16),
                    u16::from_str_radix(s2, 16),
                    u32::from_str_radix(s3, 16),
                ) {
                    if end >= start && (end - start) < 1024 {
                        for offset in 0..=(end - start) {
                            if let Some(ch) = char::from_u32(dst + offset as u32) {
                                map.entry(start + offset).or_insert_with(|| ch.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
}

fn decode_hex_bytes(hex_raw: &[u8]) -> Vec<u8> {
    let hex_chars: Vec<u8> = hex_raw
        .iter()
        .copied()
        .filter(|b| b.is_ascii_hexdigit())
        .collect();
    let mut out = Vec::with_capacity(hex_chars.len() / 2);
    let mut i = 0;
    while i < hex_chars.len() {
        let hi = hex_val(hex_chars[i]);
        let lo = if i + 1 < hex_chars.len() {
            hex_val(hex_chars[i + 1])
        } else {
            0
        };
        out.push((hi << 4) | lo);
        i += 2;
    }
    out
}

fn hex_val(b: u8) -> u8 {
    match b {
        b'0'..=b'9' => b - b'0',
        b'a'..=b'f' => b - b'a' + 10,
        b'A'..=b'F' => b - b'A' + 10,
        _ => 0,
    }
}

fn decode_utf16be_hex(hex_str: &str) -> String {
    let raw = decode_hex_bytes(hex_str.as_bytes());
    if raw.len() >= 2 && raw.len() % 2 == 0 {
        let units: Vec<u16> = raw
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        raw.iter().map(|&b| b as char).collect()
    }
}

fn decode_pdf_hex_string(bytes: &[u8], cmap: &HashMap<u16, String>) -> String {
    let raw = decode_hex_bytes(bytes);
    if raw.len() >= 2 && raw[0] == 0xFE && raw[1] == 0xFF {
        let units: Vec<u16> = raw[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if !cmap.is_empty() && raw.len() % 2 == 0 {
        let mut mapped = String::new();
        let mut hits = 0usize;
        let total = raw.len() / 2;
        for c in raw.chunks_exact(2) {
            let code = u16::from_be_bytes([c[0], c[1]]);
            if let Some(s) = cmap.get(&code) {
                mapped.push_str(s);
                hits += 1;
            } else if (32..=126).contains(&c[1]) && c[0] == 0 {
                mapped.push(c[1] as char);
            }
        }
        if hits * 2 >= total && !mapped.is_empty() {
            return mapped;
        }
    }
    let mut s = String::new();
    for &b in &raw {
        if (32..=126).contains(&b) || b >= 160 {
            s.push(b as char);
        } else if b == b'\n' || b == b'\r' || b == b'\t' {
            s.push(' ');
        }
    }
    s
}

fn decode_pdf_literal(bytes: &[u8], start: usize) -> (String, usize) {
    let mut out = Vec::new();
    let mut i = start;
    let mut depth = 1usize;

    while i < bytes.len() && depth > 0 {
        let b = bytes[i];
        if b == b'\\' && i + 1 < bytes.len() {
            i += 1;
            match bytes[i] {
                b'n' => out.push(b'\n'),
                b'r' => out.push(b'\r'),
                b't' => out.push(b'\t'),
                b'b' => out.push(0x08),
                b'f' => out.push(0x0C),
                b'(' => out.push(b'('),
                b')' => out.push(b')'),
                b'\\' => out.push(b'\\'),
                b'\r' => {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                        i += 1;
                    }
                }
                b'\n' => {}
                c if (b'0'..=b'7').contains(&c) => {
                    let mut oct = (c - b'0') as u16;
                    for _ in 0..2 {
                        if i + 1 < bytes.len() && (b'0'..=b'7').contains(&bytes[i + 1]) {
                            i += 1;
                            oct = oct * 8 + (bytes[i] - b'0') as u16;
                        } else {
                            break;
                        }
                    }
                    out.push((oct & 0xFF) as u8);
                }
                other => out.push(other),
            }
        } else if b == b'(' {
            depth += 1;
            out.push(b);
        } else if b == b')' {
            depth -= 1;
            if depth > 0 {
                out.push(b);
            }
        } else {
            out.push(b);
        }
        i += 1;
    }

    if out.len() >= 2 && out[0] == 0xFE && out[1] == 0xFF {
        let units: Vec<u16> = out[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return (String::from_utf16_lossy(&units), i);
    }

    // Decode PDFDocEncoding / WinAnsi basic bytes cleanly
    let text = out
        .into_iter()
        .map(|b| match b {
            0x91 | 0x92 => '\'',
            0x93 | 0x94 => '"',
            0x95 => '•',
            0x96 => '–',
            0x97 => '—',
            0xA0 => ' ',
            b => b as char,
        })
        .collect();
    (text, i)
}

fn extract_text_from_content_stream(stream: &[u8], cmap: &HashMap<u16, String>) -> String {
    let mut out = String::new();
    let mut i = 0;
    let len = stream.len();
    let mut in_text = false;
    let mut last_str = String::new();
    let mut in_tj_array = false;
    let mut num_buf = String::new();
    let mut prev_ty: Option<f64> = None;

    let push_newline = |buf: &mut String| {
        if !buf.ends_with('\n') && !buf.is_empty() {
            buf.push('\n');
        }
    };

    while i < len {
        let b = stream[i];

        // Skip comments
        if b == b'%' {
            while i < len && stream[i] != b'\n' && stream[i] != b'\r' {
                i += 1;
            }
            continue;
        }

        if b == b'(' && in_text {
            let (s, next_i) = decode_pdf_literal(stream, i + 1);
            i = next_i;
            if in_tj_array {
                out.push_str(&s);
            } else {
                last_str = s;
            }
            continue;
        }

        if b == b'<' && in_text {
            if i + 1 < len && stream[i + 1] == b'<' {
                i += 2;
                continue;
            }
            let start = i + 1;
            let mut end = start;
            while end < len && stream[end] != b'>' {
                end += 1;
            }
            let s = decode_pdf_hex_string(&stream[start..end], cmap);
            i = (end + 1).min(len);
            if in_tj_array {
                out.push_str(&s);
            } else {
                last_str = s;
            }
            continue;
        }

        if b == b'[' && in_text {
            in_tj_array = true;
            i += 1;
            continue;
        }
        if b == b']' && in_text && in_tj_array {
            in_tj_array = false;
            i += 1;
            continue;
        }

        if in_tj_array && (b.is_ascii_digit() || b == b'-' || b == b'.') {
            let start = i;
            i += 1;
            while i < len && (stream[i].is_ascii_digit() || stream[i] == b'.') {
                i += 1;
            }
            if let Ok(kern) = std::str::from_utf8(&stream[start..i]).unwrap_or("").parse::<f64>() {
                if kern < -120.0 && !out.ends_with(' ') && !out.ends_with('\n') {
                    out.push(' ');
                }
            }
            continue;
        }

        if b.is_ascii_digit() || b == b'-' || b == b'.' {
            let start = i;
            i += 1;
            while i < len && (stream[i].is_ascii_digit() || stream[i] == b'.' || stream[i] == b'-')
            {
                i += 1;
            }
            if in_text {
                if !num_buf.is_empty() {
                    num_buf.push(' ');
                }
                num_buf.push_str(&String::from_utf8_lossy(&stream[start..i]));
            }
            continue;
        }

        if b.is_ascii_alphabetic() || b == b'\'' || b == b'"' || b == b'*' {
            let start = i;
            i += 1;
            while i < len && (stream[i].is_ascii_alphanumeric() || stream[i] == b'*') {
                i += 1;
            }
            let op = &stream[start..i];
            match op {
                b"BT" => {
                    in_text = true;
                    num_buf.clear();
                    prev_ty = None;
                }
                b"ET" => {
                    if in_text {
                        push_newline(&mut out);
                    }
                    in_text = false;
                    in_tj_array = false;
                    last_str.clear();
                    num_buf.clear();
                }
                b"Tj" if in_text => {
                    out.push_str(&last_str);
                    last_str.clear();
                    num_buf.clear();
                }
                b"TJ" if in_text => {
                    num_buf.clear();
                }
                b"'" | b"\"" if in_text => {
                    push_newline(&mut out);
                    out.push_str(&last_str);
                    last_str.clear();
                    num_buf.clear();
                }
                b"T*" if in_text => {
                    push_newline(&mut out);
                    num_buf.clear();
                }
                b"Td" | b"TD" if in_text => {
                    let nums: Vec<f64> = num_buf
                        .split_whitespace()
                        .filter_map(|s| s.parse().ok())
                        .collect();
                    if nums.len() >= 2 {
                        let dy = nums[nums.len() - 1];
                        let dx = nums[nums.len() - 2];
                        if dy.abs() > 2.0 {
                            push_newline(&mut out);
                        } else if dx > 4.0 && !out.ends_with(' ') && !out.ends_with('\n') {
                            out.push(' ');
                        }
                    }
                    num_buf.clear();
                }
                b"Tm" if in_text => {
                    let nums: Vec<f64> = num_buf
                        .split_whitespace()
                        .filter_map(|s| s.parse().ok())
                        .collect();
                    if nums.len() >= 6 {
                        let ty = nums[nums.len() - 1];
                        if let Some(prev) = prev_ty {
                            if (ty - prev).abs() > 3.0 {
                                push_newline(&mut out);
                            } else if !out.ends_with(' ') && !out.ends_with('\n') {
                                out.push(' ');
                            }
                        }
                        prev_ty = Some(ty);
                    }
                    num_buf.clear();
                }
                _ => {
                    num_buf.clear();
                }
            }
            continue;
        }

        i += 1;
    }

    out
}

fn clean_extracted_text(raw: &str) -> String {
    let mut lines = Vec::new();
    for line in raw.lines() {
        let collapsed = line
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let filtered: String = collapsed
            .chars()
            .filter(|c| !c.is_control() || *c == ' ')
            .collect();
        let trimmed = filtered.trim();
        if !trimmed.is_empty() {
            lines.push(trimmed.to_string());
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression;
    use std::io::Write;

    fn zlib_compress(input: &[u8]) -> Vec<u8> {
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
        enc.write_all(input).expect("zlib write");
        enc.finish().expect("zlib finish")
    }

    #[test]
    fn extracts_flatedecode_pdf_with_binary_bytes_ge_0x80_without_panic() {
        let content = b"BT /F1 12 Tf 72 720 Td (Hello Binary PDF World!) Tj ET";
        let compressed = zlib_compress(content);
        assert!(
            compressed.iter().any(|&b| b >= 0x80),
            "expected FlateDecode payload to contain bytes >= 0x80"
        );

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\xFF\xFE\x80\x90\n");
        pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
        pdf.extend_from_slice(
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>\nendobj\n",
        );
        // Include an extra image-like stream packed with high bytes before real content
        pdf.extend_from_slice(
            b"5 0 obj\n<< /Subtype /Image /Length 8 >>\nstream\n\x80\x81\xFE\xFF\xC3\xA9\x90\xB5\nendstream\nendobj\n",
        );
        let hdr = format!(
            "4 0 obj\n<< /Filter /FlateDecode /Length {} >>\nstream\n",
            compressed.len()
        );
        pdf.extend_from_slice(hdr.as_bytes());
        pdf.extend_from_slice(&compressed);
        pdf.extend_from_slice(b"\nendstream\nendobj\n%%EOF\n");

        let pages = extract_pdf_pages(&pdf).expect("extract_pdf_pages should succeed");
        assert_eq!(pages.len(), 1);
        assert!(!pages[0].needs_ocr, "page should not require OCR");
        assert!(
            pages[0].text.contains("Hello Binary PDF World!"),
            "unexpected extracted text: {:?}",
            pages[0].text
        );
    }

    #[test]
    fn extracts_tounicode_arabic_hex_with_high_bytes() {
        let cmap = b"/CIDInit /ProcSet findresource begin\n\
            1 beginbfchar\n\
            <0001> <0645>\n\
            <0002> <0631>\n\
            <0003> <062D>\n\
            <0004> <0628>\n\
            <0005> <0627>\n\
            endbfchar\n";
        let cmap_z = zlib_compress(cmap);
        // Use 3 repetitions to ensure >= 12 alphanumeric chars so needs_ocr is false
        let content_z = zlib_compress(
            b"BT /F1 12 Tf <00010002000300040005> Tj 20 0 Td <00010002000300040005> Tj 20 0 Td <00010002000300040005> Tj ET",
        );

        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.7\n%\xFF\xFE\xFD\xFC\x80\x81\x82\n");
        pdf.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");
        pdf.extend_from_slice(b"2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n");
        pdf.extend_from_slice(
            b"3 0 obj\n<< /Type /Page /Parent 2 0 R /Contents [4 0 R] >>\nendobj\n",
        );
        pdf.extend_from_slice(
            format!(
                "5 0 obj\n<< /Type /CMap /Filter /FlateDecode /Length {} >>\nstream\n",
                cmap_z.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(&cmap_z);
        pdf.extend_from_slice(b"\nendstream\nendobj\n");
        pdf.extend_from_slice(
            format!(
                "4 0 obj\n<< /Filter /FlateDecode /Length {} >>\nstream\n",
                content_z.len()
            )
            .as_bytes(),
        );
        pdf.extend_from_slice(&content_z);
        pdf.extend_from_slice(b"\nendstream\nendobj\n%%EOF\n");

        let pages = extract_pdf_pages(&pdf).expect("extract_pdf_pages should succeed");
        assert_eq!(pages.len(), 1);
        assert!(
            pages[0].text.contains("مرحبا"),
            "expected Arabic text, got: {:?}",
            pages[0].text
        );
    }

    #[test]
    fn handles_malformed_high_byte_input_without_panic() {
        let garbage = vec![0xFFu8; 2048];
        let pages = extract_pdf_pages(&garbage).expect("must not fail or panic");
        assert_eq!(pages.len(), 1);
        assert!(pages[0].needs_ocr);
    }
}
