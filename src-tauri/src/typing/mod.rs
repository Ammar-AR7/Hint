pub mod hook;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

use crate::db::Database;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestionResult {
    pub input: String,
    pub suggestions: Vec<String>,
    pub segmented: Option<String>,
    pub code_detected: bool,
    pub app_name: Option<String>,
    pub rule_mode: String, // "allow" | "block" | "code_only"
}

#[derive(Default)]
struct TrieNode {
    children: BTreeMap<char, TrieNode>,
    is_word: bool,
    freq: u32,
}

pub struct WordTrie {
    root: TrieNode,
    vocab: HashSet<String>,
}

impl WordTrie {
    pub fn new() -> Self {
        Self {
            root: TrieNode::default(),
            vocab: HashSet::new(),
        }
    }

    pub fn insert(&mut self, word: &str, freq: u32) {
        let lower = word.to_lowercase();
        let mut node = &mut self.root;
        for ch in lower.chars() {
            node = node.children.entry(ch).or_default();
        }
        node.is_word = true;
        node.freq = node.freq.max(freq);
        self.vocab.insert(lower);
    }

    pub fn prefix_lookup(&self, prefix: &str, limit: usize) -> Vec<String> {
        let lower = prefix.trim().to_lowercase();
        if lower.is_empty() {
            return Vec::new();
        }
        let mut node = &self.root;
        for ch in lower.chars() {
            match node.children.get(&ch) {
                Some(next) => node = next,
                None => return Vec::new(),
            }
        }
        let mut results: Vec<(u32, String)> = Vec::new();
        let mut current = lower;
        Self::collect(node, &mut current, &mut results);
        results.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        results
            .into_iter()
            .take(limit)
            .map(|(_, w)| w)
            .collect()
    }

    fn collect(node: &TrieNode, current: &mut String, out: &mut Vec<(u32, String)>) {
        if node.is_word {
            out.push((node.freq, current.clone()));
        }
        for (ch, child) in &node.children {
            current.push(*ch);
            Self::collect(child, current, out);
            current.pop();
        }
    }

    /// Trie + DP word segmentation for concatenated Arabic or English words
    /// e.g. "كيفحالك" -> Some("كيف حالك"), "helloworld" -> Some("hello world").
    pub fn segment_word(&self, raw: &str) -> Option<String> {
        let chars: Vec<char> = raw.trim().to_lowercase().chars().collect();
        let n = chars.len();
        if n < 4 || self.vocab.contains(&raw.trim().to_lowercase()) {
            return None;
        }
        let mut dp: Vec<Option<(usize, u32)>> = vec![None; n + 1];
        dp[0] = Some((0, 0));

        for i in 0..n {
            let Some((_, cur_score)) = dp[i] else {
                continue;
            };
            let mut node = &self.root;
            for j in i..n {
                let Some(next) = node.children.get(&chars[j]) else {
                    break;
                };
                node = next;
                if node.is_word {
                    let word_len = j - i + 1;
                    // Reward longer valid words slightly to avoid splitting into 1-char pieces
                    let score = cur_score + node.freq + (word_len as u32 * 5);
                    if dp[j + 1].map(|(_, s)| score > s).unwrap_or(true) {
                        dp[j + 1] = Some((i, score));
                    }
                }
            }
        }

        dp[n]?;
        let mut parts = Vec::new();
        let mut idx = n;
        while idx > 0 {
            let (prev, _) = dp[idx]?;
            let word: String = chars[prev..idx].iter().collect();
            parts.push(word);
            idx = prev;
        }
        parts.reverse();
        if parts.len() > 1 {
            Some(parts.join(" "))
        } else {
            None
        }
    }
}

fn global_trie() -> &'static WordTrie {
    static TRIE: OnceLock<WordTrie> = OnceLock::new();
    TRIE.get_or_init(|| {
        let mut t = WordTrie::new();
        let en_words = [
            ("hello", 100), ("world", 98), ("help", 90), ("hint", 95),
            ("idle", 80), ("idler", 40), ("translate", 92), ("translation", 88),
            ("dictionary", 85), ("document", 82), ("desktop", 75), ("development", 78),
            ("program", 84), ("project", 86), ("language", 89), ("model", 87),
            ("offline", 80), ("online", 79), ("search", 83), ("settings", 81),
            ("shortcut", 76), ("suggestion", 74), ("system", 85), ("code", 92),
            ("function", 88), ("return", 87), ("const", 85), ("async", 80),
            ("await", 80), ("struct", 75), ("impl", 72), ("interface", 78),
            ("export", 79), ("import", 81), ("string", 83), ("number", 77),
            ("boolean", 74), ("window", 82), ("cursor", 70), ("smart", 84),
            ("fast", 82), ("light", 78), ("dark", 77), ("good", 90), ("morning", 85),
        ];
        for (w, f) in en_words {
            t.insert(w, f);
        }
        let ar_words = [
            ("كيف", 100), ("حالك", 98), ("مرحبا", 96), ("السلام", 95), ("عليكم", 94),
            ("شكرا", 92), ("ترجمة", 90), ("الترجمة", 89), ("قاموس", 85), ("القاموس", 84),
            ("نموذج", 88), ("لغوي", 86), ("مساعد", 82), ("الكتابة", 81), ("الذكي", 83),
            ("مشروع", 80), ("برنامج", 79), ("إعدادات", 78), ("اختصار", 77), ("ملف", 85),
            ("كود", 84), ("برمجة", 80), ("سريع", 76), ("خفيف", 75), ("تطبيق", 82),
            ("اليوم", 88), ("صباح", 85), ("الخير", 86), ("مساء", 84), ("الله", 99),
        ];
        for (w, f) in ar_words {
            t.insert(w, f);
        }
        t
    })
}

pub fn is_code_like(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.contains('{')
        || trimmed.contains('}')
        || trimmed.contains(';')
        || trimmed.contains("::")
        || trimmed.contains("->")
        || trimmed.contains("=>")
        || trimmed.contains('_')
    {
        return true;
    }
    // Detect camelCase transition (lower followed by upper inside a token)
    let mut prev_lower = false;
    for ch in trimmed.chars() {
        if prev_lower && ch.is_ascii_uppercase() {
            return true;
        }
        prev_lower = ch.is_ascii_lowercase();
    }
    false
}

pub fn get_foreground_process_name() -> Option<String> {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
            PROCESS_QUERY_LIMITED_INFORMATION,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId,
        };

        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let proc_handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 512];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            proc_handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(proc_handle);
        if ok && size > 0 {
            let full = String::from_utf16_lossy(&buf[..size as usize]);
            return full
                .rsplit('\\')
                .next()
                .map(|s| s.to_string());
        }
    }
    None
}

pub fn suggest_completions(
    db: &Database,
    input: &str,
    app_name_override: Option<&str>,
) -> SuggestionResult {
    let app_name = app_name_override
        .map(|s| s.to_string())
        .or_else(get_foreground_process_name);

    let mut rule_mode = "allow".to_string();
    if let (Some(ref name), Ok(rules)) = (&app_name, db.list_app_rules()) {
        if let Some(found) = rules
            .iter()
            .find(|r| r.process_name.eq_ignore_ascii_case(name))
        {
            rule_mode = found.mode.clone();
        }
    }

    let code_detected = rule_mode == "code_only" || is_code_like(input);
    if rule_mode == "block" {
        return SuggestionResult {
            input: input.to_string(),
            suggestions: Vec::new(),
            segmented: None,
            code_detected,
            app_name,
            rule_mode,
        };
    }

    let trie = global_trie();
    let segmented = trie.segment_word(input);
    let mut suggestions = trie.prefix_lookup(input, 5);

    // Pull additional completions from the 140K FreeDict SQLite dictionary (< 1ms)
    if suggestions.len() < 5 && !code_detected {
        let extra = crate::dictionary::suggest_words_from_freedict(input, 6);
        for w in extra {
            if !suggestions.iter().any(|s| s.eq_ignore_ascii_case(&w)) {
                suggestions.push(w);
                if suggestions.len() >= 5 {
                    break;
                }
            }
        }
    }

    if let Some(ref seg) = segmented {
        if !suggestions.contains(seg) {
            suggestions.insert(0, seg.clone());
            suggestions.truncate(5);
        }
    }

    SuggestionResult {
        input: input.to_string(),
        suggestions,
        segmented,
        code_detected,
        app_name,
        rule_mode,
    }
}
