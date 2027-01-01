use serde_json::json;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::db::app_data_dir;
use crate::models::models_dir;

const LLAMA_PORT: u16 = 18493;
const LLAMA_HOST: &str = "127.0.0.1";

static SERVER_CHILD: OnceLock<Mutex<Option<Child>>> = OnceLock::new();

fn server_slot() -> &'static Mutex<Option<Child>> {
    SERVER_CHILD.get_or_init(|| Mutex::new(None))
}

pub fn find_llama_server() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("runtime").join("llama").join("llama-server.exe"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("runtime").join("llama").join("llama-server.exe"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join("runtime").join("llama").join("llama-server.exe"));
        }
    }
    candidates.push(app_data_dir().join("runtime").join("llama").join("llama-server.exe"));
    candidates.into_iter().find(|p| p.is_file())
}

pub fn find_pro_gguf() -> Option<PathBuf> {
    let pro_dir = models_dir().join("pro");
    if !pro_dir.is_dir() {
        return None;
    }
    let entries = std::fs::read_dir(&pro_dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                if ext.eq_ignore_ascii_case("gguf") {
                    return Some(p);
                }
            }
        }
    }
    None
}

pub fn is_available() -> bool {
    find_llama_server().is_some() && find_pro_gguf().is_some()
}

fn llama_addr() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], LLAMA_PORT))
}

fn http_get_health() -> bool {
    let addr = llama_addr();
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let req = format!("GET /health HTTP/1.1\r\nHost: {LLAMA_HOST}:{LLAMA_PORT}\r\nConnection: close\r\n\r\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    resp.starts_with("HTTP/1.1 200") || resp.starts_with("HTTP/1.0 200")
}

fn ensure_server_running() -> Result<(), String> {
    if http_get_health() {
        return Ok(());
    }

    let server_exe = find_llama_server().ok_or_else(|| "llama-server.exe not found".to_string())?;
    let model_path = find_pro_gguf().ok_or_else(|| "No GGUF model found in models/pro/".to_string())?;

    {
        let mut guard = server_slot().lock().map_err(|_| "llama server lock poisoned".to_string())?;
        let alive = guard
            .as_mut()
            .and_then(|c| c.try_wait().ok().flatten())
            .is_none()
            && guard.is_some();

        if !alive {
            let threads = std::thread::available_parallelism()
                .map(|n| (n.get() / 2).clamp(4, 8))
                .unwrap_or(4);
            let mut cmd = Command::new(&server_exe);
            cmd.arg("-m")
                .arg(&model_path)
                .arg("--host")
                .arg(LLAMA_HOST)
                .arg("--port")
                .arg(LLAMA_PORT.to_string())
                .arg("-c")
                .arg("4096")
                .arg("-t")
                .arg(threads.to_string())
                .arg("-ngl")
                .arg("99") // Offload all layers to GPU (Vulkan) when available, auto-falls back to CPU
                .arg("--log-disable")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());

            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                cmd.creation_flags(CREATE_NO_WINDOW);
            }

            let child = cmd
                .spawn()
                .map_err(|e| format!("Failed spawning llama-server.exe: {e}"))?;
            *guard = Some(child);
        }
    }

    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(45) {
        if http_get_health() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    Err("Timed out waiting for local llama-server to become ready".to_string())
}

fn parse_http_json_body(raw: &str) -> Result<String, String> {
    let (_headers, body) = raw
        .split_once("\r\n\r\n")
        .ok_or_else(|| "Malformed HTTP response from llama-server".to_string())?;

    // Handle chunked transfer encoding if present
    let trimmed = body.trim();
    if let Some(start) = trimmed.find('{') {
        if let Some(end) = trimmed.rfind('}') {
            return Ok(trimmed[start..=end].to_string());
        }
    }
    Err("No JSON object in llama-server response".to_string())
}

fn has_translatable_letters(text: &str) -> bool {
    text.chars().any(|c| {
        c.is_ascii_alphabetic()
            || ('\u{0600}'..='\u{06FF}').contains(&c)
            || ('\u{0750}'..='\u{077F}').contains(&c)
    })
}

fn clean_llm_output(text: &str, target_lang: &str) -> String {
    if target_lang != "ar" && target_lang != "en" {
        return text.trim().to_string();
    }
    let filtered: String = text
        .chars()
        .filter(|&c| {
            let code = c as u32;
            c != '\u{FFFD}'
                && !(0xAC00..=0xD7AF).contains(&code) // stray Hangul
                && !(0x4E00..=0x9FFF).contains(&code) // stray CJK unified
                && !(0x3040..=0x30FF).contains(&code) // stray Kana
        })
        .collect();
    filtered.trim().to_string()
}

fn split_into_chunks(text: &str, max_chars: usize) -> Vec<String> {
    if text.chars().count() <= max_chars {
        return vec![text.to_string()];
    }
    let mut chunks = Vec::new();
    let mut current = String::new();
    for line in text.split('\n') {
        let line_len = line.chars().count();
        if line_len > max_chars {
            if !current.trim().is_empty() {
                chunks.push(current.trim_end().to_string());
                current.clear();
            }
            let mut slice_buf = String::new();
            for word in line.split_whitespace() {
                if !slice_buf.is_empty() && slice_buf.chars().count() + word.chars().count() + 1 > max_chars {
                    chunks.push(slice_buf.clone());
                    slice_buf.clear();
                }
                if !slice_buf.is_empty() {
                    slice_buf.push(' ');
                }
                slice_buf.push_str(word);
            }
            if !slice_buf.is_empty() {
                chunks.push(slice_buf);
            }
            continue;
        }
        if !current.is_empty() && current.chars().count() + line_len + 1 > max_chars {
            chunks.push(current.trim_end().to_string());
            current.clear();
        }
        current.push_str(line);
        current.push('\n');
    }
    if !current.trim().is_empty() {
        chunks.push(current.trim_end().to_string());
    }
    chunks
}

fn translate_single_chunk(text: &str, source_lang: &str, target_lang: &str, preserve_markers: bool) -> Result<String, String> {
    if !has_translatable_letters(text) {
        return Ok(text.to_string());
    }
    let target_name = if target_lang == "ar" { "Arabic" } else { "English" };
    let source_name = if source_lang == "ar" { "Arabic" } else { "English" };
    let marker_note = if preserve_markers {
        " Keep every marker like [[B0]], [[B1]], [[B2]] on its own line EXACTLY unchanged in order."
    } else {
        ""
    };
    let prompt = if !preserve_markers && text.split_whitespace().count() <= 3 && !text.contains('\n') {
        if target_lang == "ar" {
            format!(
                "You are an expert English-Arabic dictionary & technical translator. For the term \"{text}\":\n- If it is a common word/phrase, output its top accurate Arabic meanings comma-separated (e.g., يجري، يركض، يشغّل).\n- If it is a software tool, library, framework, acronym, or brand/technical term (like Vitest, Docker, React, API), DO NOT only transliterate it; instead give a concise 1-line Arabic explanation of what it is/does.\nOutput ONLY the Arabic result with no intro, quotes, or English repetition."
            )
        } else {
            format!(
                "You are an expert Arabic-English dictionary translator. For the term \"{text}\":\n- Give the top accurate English meanings comma-separated, or a concise 1-line English explanation if it is a technical/proper term.\nOutput ONLY the English result with no intro or quotes."
            )
        }
    } else {
        format!(
            "Translate the following {source_name} text into {target_name}. Output ONLY the translation without any notes, quotes, or explanation. Preserve code, numbers, URLs, and tokens like __HINT_SHIELD_0__ verbatim.{marker_note}\n\n{text}"
        )
    };
    let max_tokens = ((text.chars().count() / 2) + 256).clamp(384, 1536);

    let payload = json!({
        "model": "hy-mt1.5-1.8b",
        "messages": [
            { "role": "user", "content": prompt }
        ],
        "temperature": 0.1,
        "max_tokens": max_tokens,
        "stream": false
    });
    let body = serde_json::to_string(&payload).map_err(|e| format!("JSON serialize error: {e}"))?;

    let addr = llama_addr();
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
        .map_err(|e| format!("Failed connecting to llama-server: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(90)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let http_req = format!(
        "POST /v1/chat/completions HTTP/1.1\r\nHost: {LLAMA_HOST}:{LLAMA_PORT}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream
        .write_all(http_req.as_bytes())
        .map_err(|e| format!("Failed sending request to llama-server: {e}"))?;

    let mut raw_resp = String::new();
    stream
        .read_to_string(&mut raw_resp)
        .map_err(|e| format!("Failed reading llama-server response: {e}"))?;

    let json_str = parse_http_json_body(&raw_resp)?;
    let parsed: serde_json::Value =
        serde_json::from_str(&json_str).map_err(|e| format!("Failed parsing llama response JSON: {e}"))?;

    let content = parsed
        .pointer("/choices/0/message/content")
        .and_then(|v| v.as_str())
        .map(|s| clean_llm_output(s, target_lang))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Empty translation returned by llama-server".to_string())?;

    Ok(content)
}

pub fn translate(text: &str, source_lang: &str, target_lang: &str) -> Result<String, String> {
    if !has_translatable_letters(text) {
        return Ok(text.to_string());
    }
    ensure_server_running()?;
    let chunks = split_into_chunks(text, 950);
    let mut out = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        out.push(translate_single_chunk(&chunk, source_lang, target_lang, false)?);
    }
    Ok(out.join("\n"))
}

pub fn translate_marked_batch(text: &str, source_lang: &str, target_lang: &str) -> Result<String, String> {
    ensure_server_running()?;
    translate_single_chunk(text, source_lang, target_lang, true)
}

#[allow(dead_code)]
pub fn shutdown() {
    if let Some(slot) = SERVER_CHILD.get() {
        if let Ok(mut guard) = slot.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}
