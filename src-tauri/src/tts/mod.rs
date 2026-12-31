use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsVoiceInfo {
    pub id: String,
    pub display_name: String,
    pub language: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsSpeakResult {
    pub spoken: bool,
    pub voice_used: Option<String>,
    pub bytes_synthesized: usize,
    pub engine: String,
    pub error: Option<String>,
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

/// Synthesizes text using Windows Native TTS (`Windows.Media.SpeechSynthesis`)
/// cleanly offline without external dependencies.
pub fn speak_text(text: &str, lang: Option<&str>) -> TtsSpeakResult {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return TtsSpeakResult {
            spoken: false,
            voice_used: None,
            bytes_synthesized: 0,
            engine: "Windows.Media.SpeechSynthesis".into(),
            error: Some("Empty text".into()),
        };
    }

    #[cfg(target_os = "windows")]
    {
        use windows::core::HSTRING;
        use windows::Media::SpeechSynthesis::SpeechSynthesizer;

        match SpeechSynthesizer::new() {
            Ok(synth) => {
                let mut chosen_voice_name = None;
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
                                        break;
                                    }
                                }
                            }
                        }
                    }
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
                                error: None,
                            };
                        }
                        Err(e) => {
                            return TtsSpeakResult {
                                spoken: false,
                                voice_used: chosen_voice_name,
                                bytes_synthesized: 0,
                                engine: "Windows.Media.SpeechSynthesis".into(),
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
            engine: "Windows.Media.SpeechSynthesis".into(),
            error: Some("Windows Native TTS is only available on Windows".into()),
        }
    }
}
