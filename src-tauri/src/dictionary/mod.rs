use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::db::{app_data_dir, AcronymEntry, Database, DictionaryEntry};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PosGroup {
    pub pos: String,
    pub entries: Vec<DictionaryEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcronymDomainGroup {
    pub domain: String,
    pub entries: Vec<AcronymEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictionaryLookupResult {
    pub query: String,
    pub filter: String,
    pub exact_matches: Vec<PosGroup>,
    pub partial_matches: Vec<DictionaryEntry>,
    pub acronyms: Vec<AcronymDomainGroup>,
    pub total_hits: usize,
}

static FREEDICT_CONN: OnceLock<Option<Mutex<Connection>>> = OnceLock::new();

pub fn find_freedict_db() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("resources").join("hint_dict.db"));
            candidates.push(parent.join("hint_dict.db"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("resources").join("hint_dict.db"));
        candidates.push(cwd.join("src-tauri").join("resources").join("hint_dict.db"));
        if let Some(parent) = cwd.parent() {
            candidates.push(parent.join("src-tauri").join("resources").join("hint_dict.db"));
            candidates.push(parent.join("resources").join("hint_dict.db"));
        }
    }
    candidates.push(app_data_dir().join("resources").join("hint_dict.db"));
    candidates.into_iter().find(|p| p.is_file())
}

fn with_freedict<T, F>(f: F) -> Option<T>
where
    F: FnOnce(&Connection) -> Result<T, rusqlite::Error>,
{
    let slot = FREEDICT_CONN.get_or_init(|| {
        let path = find_freedict_db()?;
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .ok()?;
        let _ = conn.execute_batch("PRAGMA query_only = ON; PRAGMA cache_size = -8000;");
        Some(Mutex::new(conn))
    });
    let lock = slot.as_ref()?;
    let guard = lock.lock().ok()?;
    f(&guard).ok()
}

pub fn freedict_available() -> bool {
    with_freedict(|c| {
        let cnt: i64 = c.query_row("SELECT COUNT(*) FROM dict_entries", [], |r| r.get(0))?;
        Ok(cnt > 0)
    })
    .unwrap_or(false)
}

/// Normalizes Arabic & English text for forgiving offline search
/// (strips tashkeel/tatweel, unifies alef/alef-maksura/ta-marbuta, lowercases).
pub fn normalize_for_search(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut prev_space = true;
    for ch in input.trim().chars() {
        let code = ch as u32;
        // Strip Arabic diacritics (tashkeel) and tatweel
        if (0x0610..=0x061A).contains(&code)
            || (0x064B..=0x065F).contains(&code)
            || code == 0x0670
            || (0x06D6..=0x06DC).contains(&code)
            || (0x06DF..=0x06E4).contains(&code)
            || code == 0x06E7
            || code == 0x06E8
            || (0x06EA..=0x06ED).contains(&code)
            || code == 0x0640
        {
            continue;
        }
        let mapped = match ch {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            c if c.is_whitespace() => {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
                continue;
            }
            c => {
                prev_space = false;
                for lc in c.to_lowercase() {
                    out.push(lc);
                }
                continue;
            }
        };
        prev_space = false;
        out.push(mapped);
    }
    out.trim().to_string()
}

fn is_arabic_text(s: &str) -> bool {
    s.chars().any(|c| {
        let code = c as u32;
        (0x0600..=0x06FF).contains(&code) || (0x0750..=0x077F).contains(&code)
    })
}

fn fts_safe_phrase(s: &str) -> Option<String> {
    let cleaned: String = s
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '\'')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(format!("\"{}\"", trimmed.replace('"', "\"\"")))
    }
}

fn prefix_upper_bound(prefix: &str) -> String {
    let mut chars: Vec<char> = prefix.chars().collect();
    while let Some(last) = chars.pop() {
        if let Some(next) = char::from_u32(last as u32 + 1) {
            chars.push(next);
            return chars.into_iter().collect();
        }
    }
    format!("{prefix}\u{10FFFF}")
}

/// Instant prefix suggestions from the 140K FreeDict SQLite DB (< 1ms via B-tree range scan).
pub fn suggest_words_from_freedict(prefix: &str, limit: usize) -> Vec<String> {
    let norm = normalize_for_search(prefix);
    if norm.chars().count() < 2 {
        return Vec::new();
    }
    let arabic = is_arabic_text(&norm);
    let target_lang = if arabic { "ar" } else { "en" };

    let mut prefixes = vec![norm.clone()];
    if arabic && !norm.starts_with("ال") {
        prefixes.push(format!("ال{norm}"));
    }

    with_freedict(|conn| {
        let mut results = Vec::new();
        let mut seen = HashSet::new();
        let mut stmt = conn.prepare(
            "SELECT word FROM dict_entries
             WHERE word_norm >= ?1 AND word_norm < ?2 AND lang = ?3
               AND instr(word, ' ') = 0 AND length(word) <= 24
             LIMIT ?4",
        )?;
        for p in prefixes {
            let upper = prefix_upper_bound(&p);
            let rows = stmt.query_map(params![p, upper, target_lang, (limit * 4) as i64], |r| {
                r.get::<_, String>(0)
            })?;
            for row in rows {
                if let Ok(w) = row {
                    let lw = w.to_lowercase();
                    if lw != norm && seen.insert(lw) {
                        results.push(w);
                        if results.len() >= limit {
                            break;
                        }
                    }
                }
            }
            if results.len() >= limit {
                break;
            }
        }
        results.sort_by_key(|w| (w.chars().count(), w.to_lowercase()));
        results.truncate(limit);
        Ok(results)
    })
    .unwrap_or_default()
}

pub fn lookup(db: &Database, raw_query: &str, filter: &str) -> Result<DictionaryLookupResult, String> {
    let query = raw_query.trim();
    let norm_filter = match filter.trim().to_ascii_lowercase().as_str() {
        "dictionary" | "dict" => "dictionary",
        "acronyms" | "acronym" => "acronyms",
        _ => "all",
    };

    if query.is_empty() {
        return Ok(DictionaryLookupResult {
            query: String::new(),
            filter: norm_filter.to_string(),
            exact_matches: Vec::new(),
            partial_matches: Vec::new(),
            acronyms: Vec::new(),
            total_hits: 0,
        });
    }

    let q_lower = query.to_lowercase();
    let q_norm = normalize_for_search(query);
    let q_is_ar = is_arabic_text(query);
    let alt_norm = if q_is_ar {
        if q_norm.starts_with("ال") && q_norm.chars().count() > 3 {
            q_norm.trim_start_matches("ال").to_string()
        } else {
            format!("ال{q_norm}")
        }
    } else {
        q_norm.clone()
    };

    let mut exact_map: BTreeMap<String, Vec<DictionaryEntry>> = BTreeMap::new();
    let mut partial_matches: Vec<DictionaryEntry> = Vec::new();
    let mut seen_partials: HashSet<String> = HashSet::new();
    let mut acronym_map: BTreeMap<String, Vec<AcronymEntry>> = BTreeMap::new();

    // 1. Curated rich VerbAce-style seed + multi-domain acronyms from hint.db
    db.with_conn(|conn| {
        if norm_filter == "all" || norm_filter == "dictionary" {
            let mut stmt = conn
                .prepare(
                    "SELECT word, phonetics, inflections, pos, en_definition, ar_translation, is_phrase
                     FROM dictionary_fts
                     WHERE lower(word) = ?1
                        OR lower(word) LIKE ?2
                        OR lower(inflections) LIKE ?3
                        OR ar_translation LIKE ?3
                        OR lower(en_definition) LIKE ?3",
                )
                .map_err(|e| e.to_string())?;
            let prefix_like = format!("{q_lower}%");
            let contains_like = format!("%{q_lower}%");
            let rows = stmt
                .query_map(params![q_lower, prefix_like, contains_like], |r| {
                    let is_phrase_str: String = r.get(6)?;
                    Ok(DictionaryEntry {
                        word: r.get(0)?,
                        phonetics: r.get(1)?,
                        inflections: r.get(2)?,
                        pos: r.get(3)?,
                        en_definition: r.get(4)?,
                        ar_translation: r.get(5)?,
                        is_phrase: is_phrase_str == "1" || is_phrase_str.eq_ignore_ascii_case("true"),
                    })
                })
                .map_err(|e| e.to_string())?;

            for row in rows {
                let entry = row.map_err(|e| e.to_string())?;
                let wn = normalize_for_search(&entry.word);
                if entry.word.to_lowercase() == q_lower || wn == q_norm || (q_is_ar && wn == alt_norm) {
                    exact_map.entry(entry.pos.clone()).or_default().push(entry);
                } else if seen_partials.insert(entry.word.to_lowercase()) {
                    partial_matches.push(entry);
                }
            }
        }

        if norm_filter == "all" || norm_filter == "acronyms" {
            let mut stmt = conn
                .prepare(
                    "SELECT acronym, full_form, domain, ar_meaning, description
                     FROM acronyms_fts
                     WHERE lower(acronym) = ?1 OR lower(acronym) LIKE ?2 OR lower(full_form) LIKE ?3 OR ar_meaning LIKE ?3",
                )
                .map_err(|e| e.to_string())?;
            let prefix_like = format!("{q_lower}%");
            let contains_like = format!("%{q_lower}%");
            let rows = stmt
                .query_map(params![q_lower, prefix_like, contains_like], |r| {
                    Ok(AcronymEntry {
                        acronym: r.get(0)?,
                        full_form: r.get(1)?,
                        domain: r.get(2)?,
                        ar_meaning: r.get(3)?,
                        description: r.get(4)?,
                    })
                })
                .map_err(|e| e.to_string())?;

            for row in rows {
                let acr = row.map_err(|e| e.to_string())?;
                acronym_map.entry(acr.domain.clone()).or_default().push(acr);
            }
        }

        Ok(())
    })?;

    // 2. Massive offline 140K FreeDict EN↔AR database (no LLM required!)
    if norm_filter == "all" || norm_filter == "dictionary" {
        let sep = if q_is_ar { ", " } else { "، " };
        let _ = with_freedict(|fconn| {
            let mut exact_glosses: Vec<String> = Vec::new();
            let mut seen_gloss: HashSet<String> = HashSet::new();
            let mut matched_headword: Option<String> = None;

            let push_glosses = |raw: &str, out: &mut Vec<String>, seen: &mut HashSet<String>| {
                for piece in raw.split(|c| c == '،' || c == ',' || c == ';') {
                    let clean = piece.trim();
                    if clean.is_empty() {
                        continue;
                    }
                    let key = normalize_for_search(clean);
                    if seen.insert(key) && out.len() < 24 {
                        out.push(clean.to_string());
                    }
                }
            };

            // 2a. Exact headword match via idx_dict_norm IN-list (< 0.5ms)
            let mut exact_stmt = fconn.prepare(
                "SELECT word, lang, translations FROM dict_entries
                 WHERE word_norm IN (?1, ?2)
                 LIMIT 20",
            )?;
            let exact_rows = exact_stmt.query_map(params![q_norm, alt_norm], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            for row in exact_rows {
                let (word, _lang, translations) = row?;
                if matched_headword.is_none() {
                    matched_headword = Some(word);
                }
                push_glosses(&translations, &mut exact_glosses, &mut seen_gloss);
            }

            // 2b. Reverse lookup via FTS5 so searching "pay" also pulls synonyms from AR->EN
            //     and searching "بداية" pulls EN->AR entries like "beginning", "start", etc.
            let mut reverse_hits: Vec<(String, String)> = Vec::new();
            let fts_query = match (fts_safe_phrase(&q_lower), fts_safe_phrase(&alt_norm)) {
                (Some(a), Some(b)) if q_is_ar && a != b => Some(format!("{a} OR {b}")),
                (Some(a), _) => Some(a),
                _ => None,
            };
            if let Some(fq) = fts_query {
                let opposite_lang = if q_is_ar { "en" } else { "ar" };
                if let Ok(mut fts_stmt) = fconn.prepare(
                    "SELECT d.word, d.lang, d.translations
                     FROM (SELECT rowid FROM dict_fts WHERE dict_fts MATCH ?1 LIMIT 80) f
                     JOIN dict_entries d ON d.id = f.rowid
                     WHERE d.lang = ?2
                     LIMIT 30",
                ) {
                    if let Ok(rows) = fts_stmt.query_map(params![fq, opposite_lang], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                        ))
                    }) {
                        for row in rows.flatten() {
                            let (rev_word, _rev_lang, rev_trans) = row;
                            // Confirm token actually matches a gloss (avoid loose noise)
                            let token_match = rev_trans
                                .split(|c| c == '،' || c == ',' || c == ';')
                                .any(|p| {
                                    let pn = normalize_for_search(p);
                                    pn == q_norm || (q_is_ar && pn == alt_norm)
                                });
                            if token_match {
                                if exact_glosses.len() < 20 {
                                    let key = normalize_for_search(&rev_word);
                                    if seen_gloss.insert(key) {
                                        exact_glosses.push(rev_word.clone());
                                    }
                                }
                                reverse_hits.push((rev_word, rev_trans));
                            }
                        }
                    }
                }
            }

            if !exact_glosses.is_empty() {
                let display_word = matched_headword.unwrap_or_else(|| query.to_string());
                let pos_label = if q_is_ar { "ترجمة" } else { "dict" };
                let has_curated = !exact_map.is_empty();
                let dict_entry = DictionaryEntry {
                    word: display_word,
                    phonetics: String::new(),
                    inflections: String::new(),
                    pos: if has_curated { "مرادفات" } else { pos_label }.to_string(),
                    en_definition: if q_is_ar {
                        "FreeDict Arabic–English Lexicon (140K entries)".into()
                    } else {
                        "FreeDict English–Arabic Lexicon (140K entries)".into()
                    },
                    ar_translation: exact_glosses.join(sep),
                    is_phrase: query.contains(' '),
                };
                exact_map
                    .entry(dict_entry.pos.clone())
                    .or_default()
                    .push(dict_entry);
            }

            // Include reverse-matched entries as clickable related words
            for (w, tr) in reverse_hits.into_iter().take(18) {
                let lw = w.to_lowercase();
                if lw != q_lower && seen_partials.insert(lw) {
                    partial_matches.push(DictionaryEntry {
                        word: w,
                        phonetics: String::new(),
                        inflections: String::new(),
                        pos: if q_is_ar { "en" } else { "ar" }.into(),
                        en_definition: String::new(),
                        ar_translation: tr,
                        is_phrase: false,
                    });
                }
            }

            // 2c. Indexed B-tree range prefix matches (< 1ms; avoids full-table LIKE scan!)
            if partial_matches.len() < 30 {
                let mut pref_stmt = fconn.prepare(
                    "SELECT word, lang, translations FROM dict_entries
                     WHERE word_norm >= ?1 AND word_norm < ?2
                     LIMIT 40",
                )?;
                let mut candidates = vec![q_norm.clone()];
                if q_is_ar && alt_norm != q_norm {
                    candidates.push(alt_norm.clone());
                }
                for p in candidates {
                    let upper = prefix_upper_bound(&p);
                    let rows = pref_stmt.query_map(params![p, upper], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                        ))
                    })?;
                    for row in rows {
                        let (w, lang, tr) = row?;
                        let wn = normalize_for_search(&w);
                        if wn == q_norm || (q_is_ar && wn == alt_norm) {
                            continue;
                        }
                        let lw = w.to_lowercase();
                        if seen_partials.insert(lw) {
                            partial_matches.push(DictionaryEntry {
                                word: w,
                                phonetics: String::new(),
                                inflections: String::new(),
                                pos: lang,
                                en_definition: String::new(),
                                ar_translation: tr,
                                is_phrase: false,
                            });
                            if partial_matches.len() >= 35 {
                                break;
                            }
                        }
                    }
                    if partial_matches.len() >= 35 {
                        break;
                    }
                }
            }

            Ok(())
        });
    }

    // Order POS groups nicely: adj, v, n, adv, dict, synonyms, ...
    let pos_order = |p: &str| -> u8 {
        match p {
            "adj" => 0,
            "v" => 1,
            "n" => 2,
            "adv" => 3,
            "interj" => 4,
            "phrase" => 5,
            "dict" | "ترجمة" => 6,
            "مرادفات" => 7,
            _ => 9,
        }
    };
    let mut exact_matches: Vec<PosGroup> = exact_map
        .into_iter()
        .map(|(pos, entries)| PosGroup { pos, entries })
        .collect();
    exact_matches.sort_by_key(|g| (pos_order(&g.pos), g.pos.clone()));

    let mut acronyms: Vec<AcronymDomainGroup> = acronym_map
        .into_iter()
        .map(|(domain, entries)| AcronymDomainGroup { domain, entries })
        .collect();
    acronyms.sort_by_key(|g| g.domain.clone());

    let total_hits: usize = exact_matches.iter().map(|g| g.entries.len()).sum::<usize>()
        + partial_matches.len()
        + acronyms.iter().map(|g| g.entries.len()).sum::<usize>();

    Ok(DictionaryLookupResult {
        query: query.to_string(),
        filter: norm_filter.to_string(),
        exact_matches,
        partial_matches,
        acronyms,
        total_hits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_arabic_diacritics_and_hamza() {
        assert_eq!(normalize_for_search("بِدَايَةٌ"), "بدايه");
        assert_eq!(normalize_for_search("الإِسْلام"), "الاسلام");
        assert_eq!(normalize_for_search("  Pay "), "pay");
    }

    #[test]
    fn freedict_finds_english_and_arabic_words() {
        let db = Database::open_in_memory().unwrap();
        if !freedict_available() {
            return;
        }
        let start = std::time::Instant::now();
        for q in ["pay", "play", "book", "بداية", "سلام", "شمس", "حاسوب", "مرحبا"] {
            let res = lookup(&db, q, "dictionary").unwrap();
            assert!(
                res.total_hits > 0,
                "Expected FreeDict hits for '{q}', got 0"
            );
            let _ = suggest_words_from_freedict(q, 5);
        }
        let elapsed_ms = start.elapsed().as_millis();
        println!("8 FreeDict lookups + 8 prefix suggestions took {elapsed_ms} ms");
        assert!(elapsed_ms < 5000, "FreeDict queries too slow: {elapsed_ms} ms");
    }
}
