pub mod hook;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

use crate::db::Database;
use crate::dictionary;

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
    display: String,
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
        let trimmed = word.trim();
        let norm = dictionary::normalize_for_search(trimmed);
        if norm.is_empty() {
            return;
        }
        let mut node = &mut self.root;
        for ch in norm.chars() {
            node = node.children.entry(ch).or_default();
        }
        if !node.is_word || freq >= node.freq {
            node.display = trimmed.to_string();
        }
        node.is_word = true;
        node.freq = node.freq.max(freq);
        self.vocab.insert(norm);
    }

    pub fn prefix_lookup(&self, prefix: &str, limit: usize) -> Vec<String> {
        let norm = dictionary::normalize_for_search(prefix);
        if norm.is_empty() {
            return Vec::new();
        }
        let mut node = &self.root;
        for ch in norm.chars() {
            match node.children.get(&ch) {
                Some(next) => node = next,
                None => return Vec::new(),
            }
        }
        let mut results: Vec<(u32, String)> = Vec::new();
        Self::collect(node, &mut results);
        results.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for (_, w) in results {
            let key = dictionary::normalize_for_search(&w);
            if seen.insert(key) {
                out.push(w);
                if out.len() >= limit {
                    break;
                }
            }
        }
        out
    }

    fn collect(node: &TrieNode, out: &mut Vec<(u32, String)>) {
        if node.is_word && !node.display.is_empty() {
            out.push((node.freq, node.display.clone()));
        }
        for child in node.children.values() {
            Self::collect(child, out);
        }
    }

    /// Trie + DP word segmentation for concatenated Arabic (normalized) or English words
    /// e.g. "كيفحالك" -> Some("كيف حالك"), "انشاءالله" -> Some("ان شاء الله"),
    /// "helloworld" -> Some("hello world").
    pub fn segment_word(&self, raw: &str) -> Option<String> {
        let norm = dictionary::normalize_for_search(raw);
        let chars: Vec<char> = norm.chars().collect();
        let n = chars.len();
        // Guard against pathological ultra-long inputs
        if n < 4 || n > 64 || self.vocab.contains(&norm) {
            return None;
        }
        let mut dp: Vec<Option<(usize, u32, String)>> = vec![None; n + 1];
        dp[0] = Some((0, 0, String::new()));

        for i in 0..n {
            let Some((_, cur_score, _)) = dp[i].clone() else {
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
                    // Skip 1-char splits to avoid noisy fragmenting
                    if word_len < 2 && n > 4 {
                        continue;
                    }
                    let score = cur_score + node.freq + (word_len as u32 * 8);
                    if dp[j + 1].as_ref().map(|(_, s, _)| score > *s).unwrap_or(true) {
                        dp[j + 1] = Some((i, score, node.display.clone()));
                    }
                }
            }
        }

        dp[n].as_ref()?;
        let mut parts = Vec::new();
        let mut idx = n;
        while idx > 0 {
            let (prev, _, ref disp) = dp[idx].as_ref()?;
            parts.push(disp.clone());
            idx = *prev;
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
        // English high-frequency & dev words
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
            ("evening", 82), ("please", 88), ("thanks", 87), ("thank", 86),
            ("update", 84), ("version", 80), ("install", 79), ("build", 81),
            ("error", 83), ("warning", 78), ("success", 82), ("failed", 76),
            ("computer", 80), ("keyboard", 76), ("message", 84), ("question", 83),
            ("answer", 82), ("because", 87), ("before", 85), ("after", 85),
            ("between", 81), ("through", 80), ("without", 82), ("always", 84),
            ("sometimes", 76), ("really", 83), ("actually", 80), ("already", 81),
        ];
        for (w, f) in en_words {
            t.insert(w, f);
        }

        // Arabic MSA + Yemeni / Gulf / Egyptian / Levantine dialects & daily software words
        // Indexed normalized (hamza/ta-marbuta/alef-maksura/tashkeel-insensitive) while preserving natural spelling!
        let ar_words: &[(&str, u32)] = &[
            // Yemeni & common conversational
            ("أشتي", 100), ("أشوف", 94), ("أيش", 99), ("ايش", 95), ("إيش", 96),
            ("ذلحين", 95), ("دحين", 94), ("هالحين", 92), ("مابش", 96), ("مافي", 95),
            ("عشان", 99), ("علشان", 97), ("كمان", 98), ("برضه", 93), ("برضو", 92),
            ("طيب", 99), ("تمام", 99), ("أبشر", 97), ("يلا", 97), ("خلاص", 97),
            ("حلو", 95), ("ممتاز", 96), ("مضبوط", 95), ("صحيح", 94), ("غلط", 90),
            ("أكيد", 95), ("والله", 96), ("حاضر", 93), ("تسلم", 95), ("مشكور", 94),
            ("شكراً", 98), ("شكرا", 97), ("عفواً", 92), ("يعني", 98), ("بس", 95),
            ("مش", 96), ("مو", 94), ("مهما", 85), ("ممكن", 96), ("لازم", 95),
            ("ضروري", 94), ("المفروض", 96), ("عادي", 93), ("جداً", 96), ("كثير", 94),
            ("شوية", 92), ("قليل", 89), ("بعدين", 93), ("بكرة", 94), ("أمس", 91),
            ("اليوم", 96), ("الآن", 97), ("حالك", 97), ("كيفك", 98), ("كيف", 99),
            ("وين", 97), ("فين", 95), ("ليه", 95), ("ليش", 96), ("إزيك", 93),
            ("شلونك", 94), ("شخبارك", 92), ("أبغى", 96), ("أبي", 94), ("بدي", 95),
            ("عايز", 95), ("عاوز", 92), ("أيوة", 94), ("أيوه", 92), ("إيه", 91),
            ("هلا", 98), ("أهلاً", 97), ("أهلين", 94), ("مرحباً", 97), ("مرحبا", 96),
            ("مساء", 92), ("صباح", 94), ("الخير", 95), ("النور", 91), ("الفل", 88),
            ("الحمدلله", 96), ("الله", 99), ("شاء", 92), ("إن", 90), ("ما", 85),
            ("إن شاء الله", 98), ("ما شاء الله", 96), ("السلام", 98), ("عليكم", 97),
            ("وعليكم", 95), ("السلام عليكم", 97), ("صباح الخير", 95), ("مساء الخير", 94),
            ("مع السلامة", 92), ("تصبح على خير", 91), ("يعطيك", 90), ("العافية", 92),
            ("الله يعطيك العافية", 95), ("جزاك الله خير", 93), ("كيف حالك", 97),
            ("معليش", 94), ("آسف", 93), ("عفوا", 91), ("تفضل", 93), ("تكرم", 90),
            ("أقصد", 90), ("أفهم", 91), ("أعرف", 92), ("أحتاج", 94), ("أريد", 95),
            ("أقدر", 94), ("نقدر", 92), ("تقدر", 92), ("أسوي", 93), ("أفعل", 93),
            ("أعمل", 93), ("أبدأ", 92), ("أجرب", 93), ("أضغط", 91), ("أكتب", 91),
            ("أقرأ", 89), ("أرسل", 92), ("أفتح", 91), ("أغلق", 89), ("أحذف", 88),
            ("أحفظ", 90), ("اللي", 95), ("الي", 92), ("الذي", 92), ("التي", 91),
            ("هذا", 97), ("هذه", 96), ("هذيك", 91), ("ذلك", 91), ("تلك", 89),
            ("هنا", 95), ("هناك", 93), ("كذا", 95), ("كده", 93), ("هيك", 94),
            ("عندي", 94), ("عندك", 93), ("عندنا", 92), ("معك", 91), ("معي", 91),
            ("معانا", 92), ("علينا", 89), ("فيك", 88), ("فية", 87), ("فيه", 92),
            ("فينا", 87), ("كله", 91), ("كلها", 90), ("كلهم", 88), ("دايماً", 91),
            ("دائماً", 92), ("غالباً", 89), ("أحياناً", 89), ("تقريباً", 93), ("فعلاً", 92),
            ("أصلاً", 92), ("خصوصاً", 89), ("بسرعة", 92), ("بسهولة", 91), ("بسلاسة", 90),
            ("بصراحة", 92), ("مباشرة", 92), ("تلقائي", 93), ("تلقائياً", 93), ("فوري", 91),
            ("فورياً", 90), ("جاهز", 94), ("شغال", 96), ("واضح", 94), ("قريب", 90),
            ("بعيد", 88), ("سريع", 93), ("خفيف", 92), ("ثقيل", 86), ("جديد", 93),
            ("قديم", 88), ("كبير", 91), ("صغير", 90), ("طويل", 89), ("قصير", 88),
            ("مناسب", 91), ("مهم", 93), ("أهم", 90), ("أفضل", 93), ("أحسن", 93),
            ("جميل", 93), ("رائع", 92), ("مفيد", 90), ("بسيط", 90), ("متكامل", 89),
            ("مشكلة", 96), ("حل", 88), ("ملاحظة", 92), ("تفاصيل", 93), ("ميزة", 90),
            ("مميزات", 91), ("تعديل", 91), ("إصلاح", 90), ("تحسين", 91), ("فحص", 90),
            ("اختبار", 90), ("تجربة", 92), ("تشغيل", 91), ("إيقاف", 88), ("إغلاق", 89),
            // Daily tech / Hint domain Arabic words
            ("مشروع", 94), ("المشروع", 94), ("برنامج", 93), ("البرنامج", 93),
            ("تطبيق", 94), ("التطبيق", 94), ("ترجمة", 96), ("الترجمة", 96),
            ("مترجم", 92), ("المترجم", 92), ("قاموس", 93), ("القاموس", 93),
            ("نموذج", 92), ("لغوي", 90), ("مساعد", 93), ("المساعد", 92),
            ("الكتابة", 92), ("الذكي", 91), ("إعدادات", 92), ("الإعدادات", 92),
            ("اختصار", 91), ("اختصارات", 92), ("الاختصارات", 92), ("ملف", 92),
            ("الملف", 92), ("مجلد", 88), ("شاشة", 89), ("الشاشة", 90),
            ("نافذة", 89), ("النافذة", 90), ("كود", 93), ("برمجة", 90),
            ("برمجي", 88), ("تحديث", 91), ("التحديث", 90), ("تصميم", 91),
            ("التصميم", 90), ("ألوان", 91), ("الألوان", 91), ("خطوط", 90),
            ("الخطوط", 90), ("نظام", 90), ("النظام", 90), ("إنترنت", 91),
            ("الإنترنت", 90), ("سيرفر", 87), ("بيانات", 89), ("البيانات", 88),
            ("قاعدة", 88), ("مستخدم", 90), ("كلمة", 92), ("كلمات", 91),
            ("جملة", 90), ("صفحة", 91), ("صورة", 90), ("صور", 89),
            ("مستند", 89), ("النسخة", 89), ("إصدار", 90), ("الإصدار", 90),
            ("البحث", 91), ("القاموس", 93), ("العربية", 92), ("الإنجليزية", 91),
            ("اللغة", 91), ("تصريف", 89), ("تصريفات", 89), ("مرادفات", 88),
            ("معنى", 90), ("المعنى", 89), ("نطق", 90), ("النطق", 89),
            ("اقتراح", 90), ("اقتراحات", 91), ("المقترحة", 89),
            ("تخصيص", 91), ("الخلفية", 89), ("البطاقات", 88), ("العناوين", 88),
            ("الداكن", 89), ("الفاتح", 89), ("الوضع", 90), ("الجولة", 89),
            ("الإرشادية", 88),
            // Yemeni / Gulf / Egyptian / Levantine extra phrases
            ("ايش الأخبار", 88), ("كل عام", 86), ("على طول", 88), ("من فضلك", 92),
            ("لو سمحت", 93), ("يعني إيه", 87), ("ما قصرت", 90), ("الله يسلمك", 90),
            ("فاهم عليك", 88), ("مش مشكلة", 91), ("مو مشكلة", 90), ("مابش داعي", 90),
            ("بأذن الله", 89), ("بإذن الله", 91), ("على راحتك", 89), ("خذ وقتك", 89),
            ("دقيقة واحدة", 88), ("ثانية واحدة", 87), ("الوقت الحالي", 88),
            ("هسه", 89), ("هلأ", 89), ("لسه", 91), ("لسا", 89), ("بره", 86),
            ("جوه", 86), ("فوق", 90), ("تحت", 90), ("جنب", 89), ("قبل", 92),
            ("بعد", 92), ("عشان كذا", 91), ("علشان كذا", 90), ("بالنسبة", 92),
            ("بشكل", 93), ("أولاً", 91), ("ثانياً", 90), ("أخيراً", 89),
            ("حالياً", 92), ("مؤخراً", 88), ("قريباً", 90), ("مثلاً", 93),
            ("حقيقي", 90), ("بالفعل", 91), ("للأسف", 90), ("الحمد لله", 94),
        ];
        for (w, f) in ar_words {
            t.insert(w, *f);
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
            return full.rsplit('\\').next().map(|s| s.to_string());
        }
    }
    None
}

pub fn suggest_completions(
    db: &Database,
    input: &str,
    app_name_override: Option<&str>,
) -> SuggestionResult {
    suggest_completions_with_context(db, input, None, None, app_name_override)
}

/// Phone-keyboard-grade ranking pipeline:
///   - Empty `input` + `prev1`: Next-word prediction (personal trigrams/bigrams -> corpus bigrams)
///   - Non-empty `input`: segmentation -> personal context/unigrams -> corpus bigrams
///     -> (if len >= 2) custom glossary -> spoken word_freq -> built-in dialect trie -> FreeDict
pub fn suggest_completions_with_context(
    db: &Database,
    input: &str,
    prev2: Option<&str>,
    prev1: Option<&str>,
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

    let word_segmentation_enabled = db
        .get_setting("word_segmentation")
        .map(|v| v != "false")
        .unwrap_or(true);
    let code_aware_mode = db
        .get_setting("code_aware_mode")
        .unwrap_or_else(|| "auto_pause".into());

    let trimmed_input = input.trim();
    let code_detected = rule_mode == "code_only" || is_code_like(trimmed_input);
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

    if code_aware_mode == "auto_pause" && is_code_like(trimmed_input) && rule_mode != "code_only" {
        return SuggestionResult {
            input: input.to_string(),
            suggestions: Vec::new(),
            segmented: None,
            code_detected: true,
            app_name,
            rule_mode,
        };
    }

    const MAX_SUGGESTIONS: usize = 4;
    let mut suggestions: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let push_candidate = |list: &mut Vec<String>, seen_set: &mut HashSet<String>, cand: String| {
        let clean = cand.trim();
        if clean.is_empty() {
            return;
        }
        // Never waste a slot repeating the exact typed string verbatim
        // (still allow hamza/spelling upgrades like "اشتي" -> "أشتي"!)
        if !trimmed_input.is_empty() && clean == trimmed_input {
            return;
        }
        let key = dictionary::normalize_for_search(clean);
        if key.is_empty() {
            return;
        }
        if seen_set.insert(key) {
            list.push(clean.to_string());
        }
    };

    // Case A: Next-word mode (right after Space, `input` is empty)
    if trimmed_input.is_empty() {
        if let Some(p1) = prev1.filter(|s| !s.trim().is_empty()) {
            for w in db.suggest_personal_words(prev2, Some(p1), "", MAX_SUGGESTIONS) {
                push_candidate(&mut suggestions, &mut seen, w);
                if suggestions.len() >= MAX_SUGGESTIONS {
                    break;
                }
            }
            if suggestions.len() < MAX_SUGGESTIONS {
                for w in dictionary::suggest_next_words_from_bigrams(prev2, p1, "", MAX_SUGGESTIONS)
                {
                    push_candidate(&mut suggestions, &mut seen, w);
                    if suggestions.len() >= MAX_SUGGESTIONS {
                        break;
                    }
                }
            }
        }
        return SuggestionResult {
            input: input.to_string(),
            suggestions,
            segmented: None,
            code_detected,
            app_name,
            rule_mode,
        };
    }

    let norm_input = dictionary::normalize_for_search(trimmed_input);
    let char_len = norm_input.chars().count();
    let trie = global_trie();
    let segmented = if word_segmentation_enabled && char_len >= 4 {
        trie.segment_word(trimmed_input)
    } else {
        None
    };

    // 1. Word segmentation at slot 0 when detected
    if let Some(ref seg) = segmented {
        push_candidate(&mut suggestions, &mut seen, seg.clone());
    }

    // 2. Personal learned Trigrams -> Bigrams -> Unigrams (highest user personalization!)
    if suggestions.len() < MAX_SUGGESTIONS {
        for w in db.suggest_personal_words(prev2, prev1, trimmed_input, MAX_SUGGESTIONS * 2) {
            push_candidate(&mut suggestions, &mut seen, w);
            if suggestions.len() >= MAX_SUGGESTIONS {
                break;
            }
        }
    }

    // 3. Context-aware corpus bigrams/trigrams (works even after typing just 1 character!)
    if suggestions.len() < MAX_SUGGESTIONS {
        if let Some(p1) = prev1.filter(|s| !s.trim().is_empty()) {
            for w in dictionary::suggest_next_words_from_bigrams(
                prev2,
                p1,
                trimmed_input,
                MAX_SUGGESTIONS * 2,
            ) {
                push_candidate(&mut suggestions, &mut seen, w);
                if suggestions.len() >= MAX_SUGGESTIONS {
                    break;
                }
            }
        }
    }

    // Only query general prefix dictionaries once the user has typed >= 2 chars
    if char_len >= 2 {
        // 4. Custom Glossary matches
        if suggestions.len() < MAX_SUGGESTIONS {
            if let Ok(glossary) = db.list_glossary() {
                for g in glossary {
                    let gn = dictionary::normalize_for_search(&g.term);
                    if gn.starts_with(&norm_input) && g.term.trim() != trimmed_input {
                        push_candidate(&mut suggestions, &mut seen, g.term);
                        if suggestions.len() >= MAX_SUGGESTIONS {
                            break;
                        }
                    }
                }
            }
        }

        // 5. Real spoken frequency corpus (50K Arabic + Dialects + 50K English)
        if suggestions.len() < MAX_SUGGESTIONS && !code_detected {
            for w in dictionary::suggest_words_from_freq_table(trimmed_input, 12) {
                push_candidate(&mut suggestions, &mut seen, w);
                if suggestions.len() >= MAX_SUGGESTIONS {
                    break;
                }
            }
        }

        // 6. Built-in Trie (extra dialect phrases & developer keywords)
        if suggestions.len() < MAX_SUGGESTIONS {
            for w in trie.prefix_lookup(trimmed_input, 8) {
                push_candidate(&mut suggestions, &mut seen, w);
                if suggestions.len() >= MAX_SUGGESTIONS {
                    break;
                }
            }
        }

        // 7. FreeDict SQLite fallback only if still sparse
        if suggestions.len() < MAX_SUGGESTIONS && !code_detected {
            for w in dictionary::suggest_words_from_freedict(trimmed_input, 8) {
                push_candidate(&mut suggestions, &mut seen, w);
                if suggestions.len() >= MAX_SUGGESTIONS {
                    break;
                }
            }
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
