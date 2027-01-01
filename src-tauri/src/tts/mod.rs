use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::db::app_data_dir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsVoiceInfo {
    pub id: String,
    pub display_name: String,
    pub language: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsCapabilities {
    pub has_arabic: bool,
    pub has_english: bool,
    pub arabic_engine: Option<String>,
    pub english_engine: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsSpeakResult {
    pub spoken: bool,
    pub voice_used: Option<String>,
    pub bytes_synthesized: usize,
    pub engine: String,
    #[serde(default)]
    pub audio_base64: Option<String>,
    pub error: Option<String>,
}

pub fn find_piper_exe() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("runtime").join("piper").join("piper.exe"));
            candidates.push(parent.join("piper").join("piper.exe"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("runtime").join("piper").join("piper.exe"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join("runtime").join("piper").join("piper.exe"));
        }
    }
    candidates.push(
        app_data_dir()
            .join("runtime")
            .join("piper")
            .join("piper.exe"),
    );
    candidates.into_iter().find(|p| p.is_file())
}

pub fn find_piper_arabic_model() -> Option<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("models").join("tts"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("models").join("tts"));
        if let Some(parent) = cwd.parent() {
            dirs.push(parent.join("models").join("tts"));
        }
    }
    dirs.push(app_data_dir().join("models").join("tts"));

    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        let preferred = dir.join("ar_JO-kareem-medium.onnx");
        if preferred.is_file() && has_companion_json(&preferred) {
            return Some(preferred);
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                let name = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                if name.starts_with("ar_") && name.ends_with(".onnx") && has_companion_json(&p) {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn has_companion_json(onnx_path: &Path) -> bool {
    let mut json_name = onnx_path.as_os_str().to_os_string();
    json_name.push(".json");
    PathBuf::from(json_name).is_file()
}

pub fn is_piper_arabic_available() -> bool {
    find_piper_exe().is_some() && find_piper_arabic_model().is_some()
}

pub fn get_capabilities() -> TtsCapabilities {
    let voices = list_voices();
    let win_ar = voices
        .iter()
        .find(|v| v.language.to_ascii_lowercase().starts_with("ar"))
        .map(|v| v.display_name.clone());
    let win_en = voices
        .iter()
        .find(|v| v.language.to_ascii_lowercase().starts_with("en"))
        .map(|v| v.display_name.clone());

    let (has_arabic, arabic_engine) = if is_piper_arabic_available() {
        (true, Some("Piper Offline (ar_JO-kareem)".to_string()))
    } else if let Some(name) = win_ar {
        (true, Some(name))
    } else {
        (false, None)
    };

    TtsCapabilities {
        has_arabic,
        has_english: win_en.is_some(),
        arabic_engine,
        english_engine: win_en,
    }
}

pub fn list_voices() -> Vec<TtsVoiceInfo> {
    #[cfg(target_os = "windows")]
    {
        use windows::Media::SpeechSynthesis::SpeechSynthesizer;
        if let Ok(voices) = SpeechSynthesizer::AllVoices() {
            if let Ok(size) = voices.Size() {
                let mut out = Vec::with_capacity(size as usize);
                for i in 0..size {
                    if let Ok(v) = voices.GetAt(i) {
                        let id = v.Id().map(|s| s.to_string()).unwrap_or_default();
                        let display_name = v
                            .DisplayName()
                            .map(|s| s.to_string())
                            .unwrap_or_default();
                        let language = v.Language().map(|s| s.to_string()).unwrap_or_default();
                        out.push(TtsVoiceInfo {
                            id,
                            display_name,
                            language,
                        });
                    }
                }
                return out;
            }
        }
    }
    Vec::new()
}

pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn speak_with_piper(text: &str) -> Result<Vec<u8>, String> {
    let piper_exe = find_piper_exe().ok_or_else(|| "piper.exe not found".to_string())?;
    let model_path =
        find_piper_arabic_model().ok_or_else(|| "Piper Arabic model not found".to_string())?;
    let piper_dir = piper_exe
        .parent()
        .ok_or_else(|| "Invalid piper.exe path".to_string())?;

    let tmp_wav = std::env::temp_dir().join(format!("hint_tts_{}.wav", uuid::Uuid::new_v4()));
    let mut cmd = Command::new(&piper_exe);
    cmd.current_dir(piper_dir)
        .arg("-m")
        .arg(&model_path)
        .arg("-f")
        .arg(&tmp_wav)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed launching Piper TTS: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        let mut payload = text.replace(['\r', '\n'], " ");
        payload.push('\n');
        let _ = stdin.write_all(payload.as_bytes());
        let _ = stdin.flush();
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("Piper TTS execution error: {e}"))?;

    if !output.status.success() {
        let _ = std::fs::remove_file(&tmp_wav);
        let err_txt = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Piper exited with {}: {}", output.status, err_txt.trim()));
    }

    let wav_bytes = std::fs::read(&tmp_wav).map_err(|e| format!("Failed reading Piper WAV: {e}"))?;
    let _ = std::fs::remove_file(&tmp_wav);
    if wav_bytes.len() < 44 || &wav_bytes[..4] != b"RIFF" {
        return Err("Piper produced invalid WAV output".into());
    }
    Ok(wav_bytes)
}

/// Synthesizes text completely offline:
///   - Arabic: prefers local Piper TTS (`ar_JO-kareem-medium`), then Windows `ar*` voice;
///     never feeds Arabic text into an English-only voice.
///   - English: Windows Native TTS (`Windows.Media.SpeechSynthesis`).
pub fn speak_text(text: &str, lang: Option<&str>) -> TtsSpeakResult {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return TtsSpeakResult {
            spoken: false,
            voice_used: None,
            bytes_synthesized: 0,
            engine: "none".into(),
            audio_base64: None,
            error: Some("Empty text".into()),
        };
    }

    let is_arabic = lang
        .map(|l| l.to_ascii_lowercase().starts_with("ar"))
        .unwrap_or_else(|| {
            trimmed
                .chars()
                .any(|c| ('\u{0600}'..='\u{06FF}').contains(&c))
        });

    if is_arabic && is_piper_arabic_available() {
        return match speak_with_piper(trimmed) {
            Ok(wav) => TtsSpeakResult {
                spoken: true,
                voice_used: Some("Piper Arabic (Kareem)".into()),
                bytes_synthesized: wav.len(),
                engine: "piper_offline".into(),
                audio_base64: Some(encode_base64(&wav)),
                error: None,
            },
            Err(err) => TtsSpeakResult {
                spoken: false,
                voice_used: None,
                bytes_synthesized: 0,
                engine: "piper_offline".into(),
                audio_base64: None,
                error: Some(err),
            },
        };
    }

    #[cfg(target_os = "windows")]
    {
        use windows::core::HSTRING;
        use windows::Media::SpeechSynthesis::SpeechSynthesizer;

        match SpeechSynthesizer::new() {
            Ok(synth) => {
                let mut chosen_voice_name = None;
                let mut matched_requested = false;
                if let Some(target_lang) = lang {
                    let prefix = target_lang.to_ascii_lowercase();
                    if let Ok(voices) = SpeechSynthesizer::AllVoices() {
                        if let Ok(size) = voices.Size() {
                            for i in 0..size {
                                if let Ok(v) = voices.GetAt(i) {
                                    let v_lang = v
                                        .Language()
                                        .map(|s| s.to_string().to_ascii_lowercase())
                                        .unwrap_or_default();
                                    if v_lang.starts_with(&prefix) {
                                        let _ = synth.SetVoice(&v);
                                        chosen_voice_name =
                                            v.DisplayName().ok().map(|s| s.to_string());
                                        matched_requested = true;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }

                if is_arabic && !matched_requested {
                    return TtsSpeakResult {
                        spoken: false,
                        voice_used: None,
                        bytes_synthesized: 0,
                        engine: "Windows.Media.SpeechSynthesis".into(),
                        audio_base64: None,
                        error: Some("no_arabic_voice".into()),
                    };
                }

                if chosen_voice_name.is_none() {
                    chosen_voice_name = synth
                        .Voice()
                        .and_then(|v| v.DisplayName())
                        .ok()
                        .map(|s| s.to_string());
                }

                match synth.SynthesizeTextToStreamAsync(&HSTRING::from(trimmed)) {
                    Ok(op) => match op.join() {
                        Ok(stream) => {
                            let bytes = stream.Size().unwrap_or(0) as usize;
                            return TtsSpeakResult {
                                spoken: true,
                                voice_used: chosen_voice_name,
                                bytes_synthesized: bytes,
                                engine: "Windows.Media.SpeechSynthesis".into(),
                                audio_base64: None,
                                error: None,
                            };
                        }
                        Err(e) => {
                            return TtsSpeakResult {
                                spoken: false,
                                voice_used: chosen_voice_name,
                                bytes_synthesized: 0,
                                engine: "Windows.Media.SpeechSynthesis".into(),
                                audio_base64: None,
                                error: Some(format!("TTS synthesis failed: {e}")),
                            };
                        }
                    },
                    Err(e) => {
                        return TtsSpeakResult {
                            spoken: false,
                            voice_used: chosen_voice_name,
                            bytes_synthesized: 0,
                            engine: "Windows.Media.SpeechSynthesis".into(),
                            audio_base64: None,
                            error: Some(format!("TTS async start failed: {e}")),
                        };
                    }
                }
            }
            Err(e) => {
                return TtsSpeakResult {
                    spoken: false,
                    voice_used: None,
                    bytes_synthesized: 0,
                    engine: "Windows.Media.SpeechSynthesis".into(),
                    audio_base64: None,
                    error: Some(format!("SpeechSynthesizer unavailable: {e}")),
                };
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = lang;
        TtsSpeakResult {
            spoken: false,
            voice_used: None,
            bytes_synthesized: 0,
            engine: "none".into(),
            audio_base64: None,
            error: Some("no_arabic_voice".into()),
        }
    }
}
