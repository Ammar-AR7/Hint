use flate2::read::{DeflateDecoder, ZlibDecoder};
use regex::Regex;
use std::collections::HashMap;
use std::io::Read;

#[derive(Debug, Clone)]
pub struct PdfPageText {
    pub page_number: usize,
    pub text: String,
    pub needs_ocr: bool,
}

/// Pure-Rust PDF page text extractor supporting FlateDecode streams, literal
/// strings `(...)`, kerning arrays `[...] TJ`, hex strings `<...>`, UTF-16BE,
/// and basic `/ToUnicode` CMaps. Falls back honestly to `needs_ocr = true`
/// when pages contain scanned images without extractable text.
pub fn extract_pdf_pages(bytes: &[u8]) -> Result<Vec<PdfPageText>, String> {
    let raw_latin = bytes.iter().map(|&b| b as char).collect::<String>();

    // Parse indirect objects: `N G obj ... endobj`
    let obj_re = Regex::new(r"(?s)(\d+)\s+\d+\s+obj\b(.*?)\bendobj").map_err(|e| e.to_string())?;
    let mut objects: HashMap<u32, (usize, usize)> = HashMap::new();
    let mut page_order: Vec<u32> = Vec::new();
    let mut stream_obj_ids: Vec<u32> = Vec::new();

    for cap in obj_re.captures_iter(&raw_latin) {
        let Some(id_m) = cap.get(1) else { continue };
        let Some(body_m) = cap.get(2) else { continue };
        let Ok(obj_id) = id_m.as_str().parse::<u32>() else { continue };
        let start = body_m.start();
        let end = body_m.end();
        objects.insert(obj_id, (start, end));

        let body_str = &raw_latin[start..end];
        if body_str.contains("/Type /Page") && !body_str.contains("/Type /Pages") {
            page_order.push(obj_id);
        } else if body_str.contains("/Type/Page") && !body_str.contains("/Type/Pages") {
            page_order.push(obj_id);
        }
        if body_str.contains("stream") && body_str.contains("endstream") {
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
                    if let Ok(txt) = std::str::from_utf8(&decoded) {
                        parse_tounicode_cmap(txt, &mut cmap);
                    }
                }
            } else if let Some(decoded) = extract_and_decode_stream(&bytes[s..e], &dict_header) {
                if decoded.windows(10).any(|w| w == b"beginbfcha" || w == b"beginbfran") {
                    let txt = String::from_utf8_lossy(&decoded);
                    parse_tounicode_cmap(&txt, &mut cmap);
                }
            }
        }
    }

    let ref_re = Regex::new(r"(\d+)\s+\d+\s+R").map_err(|e| e.to_string())?;
    let contents_single_re =
        Regex::new(r"/Contents\s+(\d+)\s+\d+\s+R").map_err(|e| e.to_string())?;
    let contents_arr_re = Regex::new(r"(?s)/Contents\s*\[(.*?)\]").map_err(|e| e.to_string())?;

    // Try walking /Pages /Kids tree first if available for exact reading order
    let ordered_pages = resolve_page_tree_order(&raw_latin, &objects, &ref_re)
        .filter(|v| !v.is_empty())
        .unwrap_or(page_order);

    let mut pages: Vec<PdfPageText> = Vec::new();
    if !ordered_pages.is_empty() {
        for (idx, page_id) in ordered_pages.iter().enumerate() {
            let Some(&(s, e)) = objects.get(page_id) else {
                continue;
            };
            let page_body = &raw_latin[s..e];
            let mut content_ids = Vec::new();
            if let Some(cap) = contents_arr_re.captures(page_body) {
                for rcap in ref_re.captures_iter(&cap[1]) {
                    if let Ok(cid) = rcap[1].parse::<u32>() {
                        content_ids.push(cid);
                    }
                }
            } else if let Some(cap) = contents_single_re.captures(page_body) {
                if let Ok(cid) = cap[1].parse::<u32>() {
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
            let needs_ocr = cleaned.chars().filter(|c| c.is_alphanumeric()).count() < 12;
            pages.push(PdfPageText {
                page_number: idx + 1,
                text: cleaned,
                needs_ocr,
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
                        pages.push(PdfPageText {
                            page_number: pnum,
                            text: cleaned,
                            needs_ocr: false,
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
        });
    }

    Ok(pages)
}

fn resolve_page_tree_order(
    raw_latin: &str,
    objects: &HashMap<u32, (usize, usize)>,
    ref_re: &Regex,
) -> Option<Vec<u32>> {
    let root_re = Regex::new(r"/Pages\s+(\d+)\s+\d+\s+R").ok()?;
    let root_id: u32 = root_re.captures(raw_latin)?.get(1)?.as_str().parse().ok()?;
    let kids_re = Regex::new(r"(?s)/Kids\s*\[(.*?)\]").ok()?;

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
        let body = &raw_latin[s..e];
        if let Some(cap) = kids_re.captures(body) {
            let mut kids = Vec::new();
            for rcap in ref_re.captures_iter(&cap[1]) {
                if let Ok(kid_id) = rcap[1].parse::<u32>() {
                    kids.push(kid_id);
                }
            }
            // Push reversed so first kid pops first
            for kid in kids.into_iter().rev() {
                stack.push(kid);
            }
        } else if body.contains("/Type /Page") || body.contains("/Type/Page") {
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
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn parse_tounicode_cmap(cmap_text: &str, map: &mut HashMap<u16, String>) {
    let bfchar_re = Regex::new(r"(?s)beginbfchar(.*?)endbfchar").ok();
    let pair_re = Regex::new(r"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>").ok();
    if let (Some(sec_re), Some(p_re)) = (bfchar_re, pair_re) {
        for sec in sec_re.captures_iter(cmap_text) {
            for p in p_re.captures_iter(&sec[1]) {
                if let Ok(code) = u16::from_str_radix(&p[1], 16) {
                    let target = decode_utf16be_hex(&p[2]);
                    if !target.is_empty() {
                        map.entry(code).or_insert(target);
                    }
                }
            }
        }
    }

    let bfrange_re = Regex::new(r"(?s)beginbfrange(.*?)endbfrange").ok();
    let range_re = Regex::new(r"<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>\s*<([0-9A-Fa-f]+)>").ok();
    if let (Some(sec_re), Some(r_re)) = (bfrange_re, range_re) {
        for sec in sec_re.captures_iter(cmap_text) {
            for r in r_re.captures_iter(&sec[1]) {
                if let (Ok(start), Ok(end), Ok(dst)) = (
                    u16::from_str_radix(&r[1], 16),
                    u16::from_str_radix(&r[2], 16),
                    u32::from_str_radix(&r[3], 16),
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
