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
    #[serde(default)]
    pub compound_matches: Vec<DictionaryEntry>,
    pub acronyms: Vec<AcronymDomainGroup>,
    pub total_hits: usize,
}

struct FreeDictSchema {
    has_enriched_cols: bool,
    has_senses_table: bool,
    has_compounds_table: bool,
    has_tail_token: bool,
    has_word_freq: bool,
    has_word_bigrams: bool,
}

struct FreeDictHandle {
    conn: Mutex<Connection>,
    schema: FreeDictSchema,
}

static FREEDICT_CONN: OnceLock<Option<FreeDictHandle>> = OnceLock::new();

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

fn inspect_schema(conn: &Connection) -> FreeDictSchema {
    let table_exists = |name: &str| -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
            params![name],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
            > 0
    };

    let has_col = |table: &str, col: &str| -> bool {
        let sql = format!("PRAGMA table_info({table})");
        let Ok(mut stmt) = conn.prepare(&sql) else {
            return false;
        };
        let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1)) else {
            return false;
        };
        let found = rows.flatten().any(|name| name == col);
        found
    };

    let has_enriched_cols = has_col("dict_entries", "phonetics")
        && has_col("dict_entries", "pos")
        && has_col("dict_entries", "inflections")
        && has_col("dict_entries", "en_definition");
    let has_senses_table = table_exists("dict_senses");
    let has_compounds_table = table_exists("dict_compounds");
    let has_tail_token = has_compounds_table && has_col("dict_compounds", "tail_token");
    let has_word_freq = table_exists("word_freq");
    let has_word_bigrams = table_exists("word_bigrams");

    FreeDictSchema {
        has_enriched_cols,
        has_senses_table,
        has_compounds_table,
        has_tail_token,
        has_word_freq,
        has_word_bigrams,
    }
}

fn with_freedict<T, F>(f: F) -> Option<T>
where
    F: FnOnce(&Connection, &FreeDictSchema) -> Result<T, rusqlite::Error>,
{
    let slot = FREEDICT_CONN.get_or_init(|| {
        let path = find_freedict_db()?;
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .ok()?;
        let _ = conn.execute_batch("PRAGMA query_only = ON; PRAGMA cache_size = -12000;");
        let schema = inspect_schema(&conn);
        Some(FreeDictHandle {
            conn: Mutex::new(conn),
            schema,
        })
    });
    let handle = slot.as_ref()?;
    let guard = handle.conn.lock().ok()?;
    f(&guard, &handle.schema).ok()
}

pub fn freedict_available() -> bool {
    with_freedict(|c, _| {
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

fn is_compound_term(word: &str) -> bool {
    word.contains(' ') || word.contains('-')
}

fn format_def_with_example(definition: &str, example: &str) -> String {
    let def_clean = definition.trim();
    let ex_clean = example.trim();
    if def_clean.is_empty() {
        String::new()
    } else if ex_clean.is_empty() {
        def_clean.to_string()
    } else {
        format!("{def_clean} — e.g. \"{ex_clean}\"")
    }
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

pub(crate) fn prefix_upper_bound(prefix: &str) -> String {
    let mut chars: Vec<char> = prefix.chars().collect();
    while let Some(last) = chars.pop() {
        if let Some(next) = char::from_u32(last as u32 + 1) {
            chars.push(next);
            return chars.into_iter().collect();
        }
    }
    format!("{prefix}\u{10FFFF}")
}

/// Real spoken-frequency prefix suggestions from `word_freq` (AR dialects/MSA + EN).
pub fn suggest_words_from_freq_table(prefix: &str, limit: usize) -> Vec<String> {
    let norm = normalize_for_search(prefix);
    if norm.chars().count() < 2 {
        return Vec::new();
    }
    let arabic = is_arabic_text(&norm);
    let target_lang = if arabic { "ar" } else { "en" };

    with_freedict(|conn, schema| {
        if !schema.has_word_freq {
            return Ok(Vec::new());
        }
        let mut results: Vec<(i64, String)> = Vec::new();
        let mut seen = HashSet::new();
        let mut prefixes = vec![norm.clone()];
        if arabic && !norm.starts_with("ال") {
            prefixes.push(format!("ال{norm}"));
        }
        let mut stmt = conn.prepare(
            "SELECT word, freq FROM word_freq
             WHERE lang = ?1 AND word_norm >= ?2 AND word_norm < ?3
             ORDER BY freq DESC
             LIMIT ?4",
        )?;
        for (idx, p) in prefixes.iter().enumerate() {
            let upper = prefix_upper_bound(p);
            let rows = stmt.query_map(params![target_lang, p, upper, (limit * 2) as i64], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })?;
            for row in rows.flatten() {
                let (w, freq) = row;
                let key = normalize_for_search(&w);
                if seen.insert(key) {
                    // Slight preference for direct prefix match over ال-prefixed match
                    let adjusted = if idx == 0 { freq } else { (freq * 3) / 4 };
                    results.push((adjusted, w));
                }
            }
        }
        results.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.chars().count().cmp(&b.1.chars().count())));
        Ok(results.into_iter().take(limit).map(|(_, w)| w).collect())
    })
    .unwrap_or_default()
}

/// Context-aware next-word predictions from `word_bigrams` (supports 2-word and 1-word contexts,
/// with optional prefix filtering).
pub fn suggest_next_words_from_bigrams(
    prev2: Option<&str>,
    prev1: &str,
    prefix: &str,
    limit: usize,
) -> Vec<String> {
    let p1 = normalize_for_search(prev1);
    if p1.is_empty() {
        return Vec::new();
    }
    let norm_prefix = normalize_for_search(prefix);
    let arabic = is_arabic_text(&p1) || is_arabic_text(&norm_prefix);
    let target_lang = if arabic { "ar" } else { "en" };

    let mut ctx_keys = Vec::new();
    if let Some(p2_raw) = prev2 {
        let p2 = normalize_for_search(p2_raw);
        if !p2.is_empty() {
            ctx_keys.push(format!("{p2} {p1}"));
        }
    }
    ctx_keys.push(p1);

    with_freedict(|conn, schema| {
        if !schema.has_word_bigrams {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let lim = (limit * 2).max(6) as i64;
        for ctx in ctx_keys {
            let rows_vec: Vec<String> = if norm_prefix.is_empty() {
                let mut stmt = conn.prepare(
                    "SELECT next_word FROM word_bigrams
                     WHERE lang = ?1 AND prev_norm = ?2
                     ORDER BY score DESC LIMIT ?3",
                )?;
                let mapped = stmt.query_map(params![target_lang, ctx, lim], |r| r.get::<_, String>(0))?;
                mapped.flatten().collect()
            } else {
                let upper = prefix_upper_bound(&norm_prefix);
                let mut stmt = conn.prepare(
                    "SELECT next_word FROM word_bigrams
                     WHERE lang = ?1 AND prev_norm = ?2 AND next_norm >= ?3 AND next_norm < ?4
                     ORDER BY score DESC LIMIT ?5",
                )?;
                let mapped = stmt.query_map(
                    params![target_lang, ctx, norm_prefix, upper, lim],
                    |r| r.get::<_, String>(0),
                )?;
                mapped.flatten().collect()
            };
            for w in rows_vec {
                let key = normalize_for_search(&w);
                if seen.insert(key) {
                    out.push(w);
                    if out.len() >= limit {
                        return Ok(out);
                    }
                }
            }
        }
        Ok(out)
    })
    .unwrap_or_default()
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

    with_freedict(|conn, _| {
        let mut results = Vec::new();
        let mut seen = HashSet::new();
        let mut stmt = conn.prepare(
            "SELECT word FROM dict_entries
             WHERE word_norm >= ?1 AND word_norm < ?2 AND +lang = ?3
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

const MAX_PARTIAL_MATCHES: usize = 30;
const MAX_COMPOUND_MATCHES: usize = 24;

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
            compound_matches: Vec::new(),
            acronyms: Vec::new(),
            total_hits: 0,
        });
    }

    let q_lower = query.to_lowercase();
    let q_norm = normalize_for_search(query);
    let q_is_ar = is_arabic_text(query);
    let alt_norm = if q_is_ar {
        if q_norm.starts_with("ال") && q_norm.chars().count() > 3 {
            q_norm.strip_prefix("ال").unwrap_or(&q_norm).to_string()
        } else {
            format!("ال{q_norm}")
        }
    } else {
        q_norm.clone()
    };

    let mut exact_map: BTreeMap<String, Vec<DictionaryEntry>> = BTreeMap::new();
    let mut partial_matches: Vec<DictionaryEntry> = Vec::new();
    let mut seen_partials: HashSet<String> = HashSet::new();
    let mut compound_matches: Vec<DictionaryEntry> = Vec::new();
    let mut seen_compounds: HashSet<String> = HashSet::new();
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
                } else if entry.is_phrase || is_compound_term(&entry.word) {
                    let key = normalize_for_search(&entry.word);
                    if seen_compounds.insert(key) && compound_matches.len() < MAX_COMPOUND_MATCHES {
                        compound_matches.push(entry);
                    }
                } else {
                    let key = entry.word.to_lowercase();
                    if seen_partials.insert(key) {
                        partial_matches.push(entry);
                    }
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

    // 2. Enriched offline FreeDict + CMUdict IPA + Open English WordNet 2026 DB (no LLM!)
    if norm_filter == "all" || norm_filter == "dictionary" {
        let sep = if q_is_ar { ", " } else { "، " };
        let _ = with_freedict(|fconn, schema| {
            let mut exact_glosses: Vec<String> = Vec::new();
            let mut seen_gloss: HashSet<String> = HashSet::new();
            let mut matched_headword: Option<String> = None;
            let mut fd_ipa = String::new();
            let mut fd_pos = String::new();
            let mut fd_inflections = String::new();
            let mut fd_en_def = String::new();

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
            // Collect q_norm matches separately from alt_norm (e.g. ال-prefixed/stripped Arabic)
            // so "البيت" stays clean ("Home") instead of pulling "بيت" -> "Bett, Pete",
            // while "بداية" still falls back cleanly to "البداية".
            let mut primary_rows: Vec<(String, String, String, String, String, String, String)> = Vec::new();
            let mut alt_rows: Vec<(String, String, String, String, String, String, String)> = Vec::new();
            if schema.has_enriched_cols {
                let mut exact_stmt = fconn.prepare(
                    "SELECT word, word_norm, lang, translations, phonetics, pos, inflections, en_definition
                     FROM dict_entries
                     WHERE word_norm IN (?1, ?2)
                     LIMIT 20",
                )?;
                let exact_rows = exact_stmt.query_map(params![q_norm, alt_norm], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, String>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                    ))
                })?;
                for row in exact_rows {
                    let (word, wn, lang, translations, ipa, pos, infl, defn) = row?;
                    if wn == q_norm {
                        primary_rows.push((word, lang, translations, ipa, pos, infl, defn));
                    } else {
                        alt_rows.push((word, lang, translations, ipa, pos, infl, defn));
                    }
                }
            } else {
                let mut exact_stmt = fconn.prepare(
                    "SELECT word, word_norm, lang, translations FROM dict_entries
                     WHERE word_norm IN (?1, ?2)
                     LIMIT 20",
                )?;
                let exact_rows = exact_stmt.query_map(params![q_norm, alt_norm], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                })?;
                for row in exact_rows {
                    let (word, wn, lang, translations) = row?;
                    let tuple = (word, lang, translations, String::new(), String::new(), String::new(), String::new());
                    if wn == q_norm {
                        primary_rows.push(tuple);
                    } else {
                        alt_rows.push(tuple);
                    }
                }
            }
            let had_primary_exact = !primary_rows.is_empty();
            let chosen_rows = if had_primary_exact { primary_rows } else { alt_rows };
            for (word, _lang, translations, ipa, pos, infl, defn) in chosen_rows {
                if matched_headword.is_none() {
                    matched_headword = Some(word);
                }
                if fd_ipa.is_empty() && !ipa.is_empty() {
                    fd_ipa = ipa;
                }
                if fd_pos.is_empty() && !pos.is_empty() {
                    fd_pos = pos;
                }
                if fd_inflections.is_empty() && !infl.is_empty() {
                    fd_inflections = infl;
                }
                if fd_en_def.is_empty() && !defn.is_empty() {
                    fd_en_def = defn;
                }
                push_glosses(&translations, &mut exact_glosses, &mut seen_gloss);
            }

            // 2b. Real POS senses + IPA + inflections + English defs/examples from dict_senses (< 0.3ms)
            let mut sense_groups: BTreeMap<String, Vec<(String, String, String, String, String)>> =
                BTreeMap::new();
            let mut primary_sense_ipa = String::new();
            let mut primary_sense_word: Option<String> = None;
            if schema.has_senses_table && !q_is_ar {
                if let Ok(mut s_stmt) = fconn.prepare(
                    "SELECT word, pos, phonetics, inflections, en_definition, example
                     FROM dict_senses
                     WHERE word_norm = ?1
                     LIMIT 24",
                ) {
                    if let Ok(rows) = s_stmt.query_map(params![q_norm], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, String>(4)?,
                            r.get::<_, String>(5)?,
                        ))
                    }) {
                        for row in rows.flatten() {
                            let (word, pos, ipa, infl, defn, example) = row;
                            if primary_sense_word.is_none() {
                                primary_sense_word = Some(word.clone());
                            }
                            if primary_sense_ipa.is_empty() && !ipa.is_empty() {
                                primary_sense_ipa = ipa.clone();
                            }
                            let full_def = format_def_with_example(&defn, &example);
                            sense_groups
                                .entry(pos)
                                .or_default()
                                .push((word, ipa, infl, full_def, example));
                        }
                    }
                }
            }

            let best_ipa = if !primary_sense_ipa.is_empty() {
                primary_sense_ipa
            } else {
                fd_ipa
            };

            // Backfill missing IPA / inflections on any curated entries from hint.db
            for entries in exact_map.values_mut() {
                for entry in entries.iter_mut() {
                    if entry.phonetics.is_empty() && !best_ipa.is_empty() {
                        entry.phonetics = best_ipa.clone();
                    }
                    if entry.inflections.is_empty() || !entry.inflections.contains(':') {
                        if let Some(slist) = sense_groups.get(&entry.pos) {
                            if let Some(infl) = slist.iter().find(|s| !s.2.is_empty()) {
                                entry.inflections = infl.2.clone();
                            }
                        } else if !fd_inflections.is_empty() && entry.inflections.is_empty() {
                            entry.inflections = fd_inflections.clone();
                        }
                    }
                }
            }

            // 2c. Reverse lookup via subquery-ordered FTS5 (NEVER flip JOIN order!)
            let mut reverse_hits: Vec<(String, String)> = Vec::new();
            let fts_query = match (fts_safe_phrase(&q_lower), fts_safe_phrase(&alt_norm)) {
                (Some(a), Some(b)) if q_is_ar && a != b => Some(format!("{a} OR {b}")),
                (Some(a), _) => Some(a),
                _ => None,
            };
            if let Some(ref fq) = fts_query {
                let opposite_lang = if q_is_ar { "en" } else { "ar" };
                if let Ok(mut fts_stmt) = fconn.prepare_cached(
                    "WITH f AS MATERIALIZED (
                         SELECT rowid FROM dict_fts WHERE dict_fts MATCH ?1 LIMIT 80
                     )
                     SELECT d.word, d.lang, d.translations
                     FROM f
                     CROSS JOIN dict_entries d ON d.id = f.rowid
                     WHERE +d.lang = ?2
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
                            let token_match = rev_trans
                                .split(|c| c == '،' || c == ',' || c == ';')
                                .any(|p| {
                                    let pn = normalize_for_search(p);
                                    pn == q_norm || (q_is_ar && !had_primary_exact && pn == alt_norm)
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

            // 2d. Populate exact_matches from dict_senses (grouped by REAL POS!) and FreeDict glosses
            let had_curated = !exact_map.is_empty();
            let combined_gloss = exact_glosses.join(sep);

            if !sense_groups.is_empty() && !q_is_ar {
                // Attach any real POS group not already provided by curated seed entries
                let mut attached_gloss = false;
                for (pos, items) in sense_groups {
                    if exact_map.contains_key(&pos) {
                        continue;
                    }
                    let mut group_entries = Vec::new();
                    for (idx, (word, ipa, infl, full_def, _ex)) in items.into_iter().enumerate() {
                        // Put Arabic translation on the first sense of each POS group (avoid repeating identical gloss walls)
                        let ar_tr = if idx == 0 && !had_curated {
                            attached_gloss = true;
                            combined_gloss.clone()
                        } else {
                            String::new()
                        };
                        group_entries.push(DictionaryEntry {
                            word,
                            phonetics: if !ipa.is_empty() { ipa } else { best_ipa.clone() },
                            inflections: infl,
                            pos: pos.clone(),
                            en_definition: full_def,
                            ar_translation: ar_tr,
                            is_phrase: is_compound_term(query),
                        });
                    }
                    if !group_entries.is_empty() {
                        exact_map.entry(pos).or_default().extend(group_entries);
                    }
                }
                // If curated entries existed AND FreeDict had extra synonyms not yet shown, expose clean synonyms group
                if had_curated && !attached_gloss && !exact_glosses.is_empty() {
                    let display_word = matched_headword
                        .clone()
                        .or_else(|| primary_sense_word.clone())
                        .unwrap_or_else(|| query.to_string());
                    exact_map
                        .entry("مرادفات".to_string())
                        .or_default()
                        .push(DictionaryEntry {
                            word: display_word,
                            phonetics: best_ipa.clone(),
                            inflections: String::new(),
                            pos: "مرادفات".to_string(),
                            en_definition: String::new(),
                            ar_translation: combined_gloss.clone(),
                            is_phrase: is_compound_term(query),
                        });
                }
            } else if !exact_glosses.is_empty() {
                let display_word = matched_headword.unwrap_or_else(|| query.to_string());
                let pos_label = if had_curated {
                    "مرادفات".to_string()
                } else if q_is_ar {
                    "ترجمة".to_string()
                } else if !fd_pos.is_empty() {
                    fd_pos
                } else {
                    "dict".to_string()
                };
                let dict_entry = DictionaryEntry {
                    word: display_word,
                    phonetics: best_ipa.clone(),
                    inflections: fd_inflections,
                    pos: pos_label.clone(),
                    // NEVER emit placeholder "FreeDict ... Lexicon (140K entries)" text!
                    en_definition: if q_is_ar { String::new() } else { fd_en_def },
                    ar_translation: combined_gloss,
                    is_phrase: is_compound_term(query),
                };
                exact_map.entry(pos_label).or_default().push(dict_entry);
            }

            // 2e. Compound expressions & multi-word phrases (separate from single-word partial_matches!)
            // Source 1: dict_compounds via idx_compounds_head (+ optional idx_compounds_tail) (< 0.4ms)
            if schema.has_compounds_table && !q_is_ar {
                if let Ok(mut c_stmt) = fconn.prepare(
                    "SELECT word, pos, en_definition, example, ar_translation
                     FROM dict_compounds
                     WHERE head_token = ?1
                     ORDER BY CASE WHEN length(trim(ar_translation)) > 0 THEN 0 ELSE 1 END ASC, length(word) ASC
                     LIMIT 60",
                ) {
                    if let Ok(rows) = c_stmt.query_map(params![q_norm], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, String>(4)?,
                        ))
                    }) {
                        for row in rows.flatten() {
                            let (word, pos, defn, ex, ar_tr) = row;
                            let key = normalize_for_search(&word);
                            if key != q_norm
                                && seen_compounds.insert(key)
                                && compound_matches.len() < MAX_COMPOUND_MATCHES
                            {
                                compound_matches.push(DictionaryEntry {
                                    word,
                                    phonetics: String::new(),
                                    inflections: String::new(),
                                    pos,
                                    en_definition: format_def_with_example(&defn, &ex),
                                    ar_translation: ar_tr,
                                    is_phrase: true,
                                });
                            }
                        }
                    }
                }

                if schema.has_tail_token && compound_matches.len() < MAX_COMPOUND_MATCHES {
                    if let Ok(mut t_stmt) = fconn.prepare(
                        "SELECT word, pos, en_definition, example, ar_translation
                         FROM dict_compounds
                         WHERE tail_token = ?1
                         ORDER BY CASE WHEN length(trim(ar_translation)) > 0 THEN 0 ELSE 1 END ASC, length(word) ASC
                         LIMIT 32",
                    ) {
                        if let Ok(rows) = t_stmt.query_map(params![q_norm], |r| {
                            Ok((
                                r.get::<_, String>(0)?,
                                r.get::<_, String>(1)?,
                                r.get::<_, String>(2)?,
                                r.get::<_, String>(3)?,
                                r.get::<_, String>(4)?,
                            ))
                        }) {
                            for row in rows.flatten() {
                                let (word, pos, defn, ex, ar_tr) = row;
                                let key = normalize_for_search(&word);
                                if key != q_norm
                                    && seen_compounds.insert(key)
                                    && compound_matches.len() < MAX_COMPOUND_MATCHES
                                {
                                    compound_matches.push(DictionaryEntry {
                                        word,
                                        phonetics: String::new(),
                                        inflections: String::new(),
                                        pos,
                                        en_definition: format_def_with_example(&defn, &ex),
                                        ar_translation: ar_tr,
                                        is_phrase: true,
                                    });
                                }
                            }
                        }
                    }
                }
            }

            // Source 2: FreeDict same-language multi-word entries via subquery-ordered FTS5 (< 0.8ms)
            // Query exact q_lower first so "البيت" surfaces "البيت الريفي" / "البيت الزجاجي" / "ربّة البيت"
            // before alt_norm ("بيت") phrases.
            let mut comp_fts_queries: Vec<String> = Vec::new();
            if let Some(a) = fts_safe_phrase(&q_lower) {
                comp_fts_queries.push(a);
            }
            if q_is_ar && alt_norm != q_norm && compound_matches.len() < 8 {
                if let Some(b) = fts_safe_phrase(&alt_norm) {
                    comp_fts_queries.push(b);
                }
            }
            let same_lang = if q_is_ar { "ar" } else { "en" };
            for cfq in comp_fts_queries {
                if compound_matches.len() >= MAX_COMPOUND_MATCHES {
                    break;
                }
                if let Ok(mut cf_stmt) = fconn.prepare_cached(
                    "WITH f AS MATERIALIZED (
                         SELECT rowid FROM dict_fts WHERE dict_fts MATCH ?1 LIMIT 80
                     )
                     SELECT d.word, d.lang, d.translations
                     FROM f
                     CROSS JOIN dict_entries d ON d.id = f.rowid
                     WHERE +d.lang = ?2 AND (instr(d.word, ' ') > 0 OR instr(d.word, '-') > 0)
                     LIMIT 40",
                ) {
                    if let Ok(rows) = cf_stmt.query_map(params![cfq, same_lang], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?,
                        ))
                    }) {
                        for row in rows.flatten() {
                            let (w, _lang, tr) = row;
                            let wn = normalize_for_search(&w);
                            if wn == q_norm || (q_is_ar && wn == alt_norm) {
                                continue;
                            }
                            let contains_token = wn
                                .split(|c: char| c.is_whitespace() || c == '-')
                                .any(|tok| tok == q_norm || (q_is_ar && tok == alt_norm));
                            if contains_token
                                && seen_compounds.insert(wn)
                                && compound_matches.len() < MAX_COMPOUND_MATCHES
                            {
                                compound_matches.push(DictionaryEntry {
                                    word: w,
                                    phonetics: String::new(),
                                    inflections: String::new(),
                                    pos: "phrase".to_string(),
                                    en_definition: String::new(),
                                    ar_translation: tr,
                                    is_phrase: true,
                                });
                            }
                        }
                    }
                }
            }

            // 2f. Single-word related/partial matches (reverse hits + B-tree prefix scan)
            for (w, tr) in reverse_hits.into_iter().take(18) {
                if is_compound_term(&w) {
                    let key = normalize_for_search(&w);
                    if key != q_norm
                        && seen_compounds.insert(key)
                        && compound_matches.len() < MAX_COMPOUND_MATCHES
                    {
                        compound_matches.push(DictionaryEntry {
                            word: w,
                            phonetics: String::new(),
                            inflections: String::new(),
                            pos: "phrase".to_string(),
                            en_definition: String::new(),
                            ar_translation: tr,
                            is_phrase: true,
                        });
                    }
                } else {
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
            }

            // Indexed B-tree range prefix scan (< 0.8ms; avoids full-table LIKE scan!)
            if partial_matches.len() < MAX_PARTIAL_MATCHES + 10 {
                let mut pref_stmt = fconn.prepare(
                    "SELECT word, lang, translations FROM dict_entries
                     WHERE word_norm >= ?1 AND word_norm < ?2
                     LIMIT 60",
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
                        if is_compound_term(&w) {
                            let is_direct_compound = wn
                                .split(|c: char| c.is_whitespace() || c == '-')
                                .any(|tok| tok == q_norm || (q_is_ar && tok == alt_norm));
                            if is_direct_compound
                                && seen_compounds.insert(wn)
                                && compound_matches.len() < MAX_COMPOUND_MATCHES
                            {
                                compound_matches.push(DictionaryEntry {
                                    word: w,
                                    phonetics: String::new(),
                                    inflections: String::new(),
                                    pos: "phrase".to_string(),
                                    en_definition: String::new(),
                                    ar_translation: tr,
                                    is_phrase: true,
                                });
                            }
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
                            if partial_matches.len() >= MAX_PARTIAL_MATCHES + 20 {
                                break;
                            }
                        }
                    }
                    if partial_matches.len() >= MAX_PARTIAL_MATCHES + 20 {
                        break;
                    }
                }
            }

            Ok(())
        });
    }

    // Sort compound_matches: exact query-norm match before alt_norm, leading before medial, Arabic translation first, shortest
    compound_matches.sort_by_key(|e| {
        let wn = normalize_for_search(&e.word);
        let rank = if wn.starts_with(&format!("{q_norm} ")) || wn.starts_with(&format!("{q_norm}-")) {
            0u8
        } else if wn
            .split(|c: char| c.is_whitespace() || c == '-')
            .any(|tok| tok == q_norm)
        {
            1u8
        } else if q_is_ar && (wn.starts_with(&format!("{alt_norm} ")) || wn.starts_with(&format!("{alt_norm}-"))) {
            2u8
        } else {
            3u8
        };
        let has_ar = if !e.ar_translation.is_empty() { 0u8 } else { 1u8 };
        (rank, has_ar, e.word.chars().count(), e.word.to_lowercase())
    });
    compound_matches.truncate(MAX_COMPOUND_MATCHES);

    // Sort single-word partial_matches: direct prefix matches first, then shortest/most relevant
    partial_matches.sort_by_key(|e| {
        let wn = normalize_for_search(&e.word);
        let starts_q = if wn.starts_with(&q_norm) || (q_is_ar && wn.starts_with(&alt_norm)) {
            0u8
        } else {
            1u8
        };
        (starts_q, e.word.chars().count(), e.word.to_lowercase())
    });
    partial_matches.truncate(MAX_PARTIAL_MATCHES);

    // Order POS groups cleanly (VerbAce style)
    let pos_order = |p: &str| -> u8 {
        match p {
            "adj" => 0,
            "v" => 1,
            "n" => 2,
            "adv" => 3,
            "conj" => 4,
            "prep" => 5,
            "det" => 6,
            "pron" => 7,
            "aux" => 8,
            "interj" => 9,
            "phrase" => 10,
            "dict" | "ترجمة" => 11,
            "مرادفات" => 12,
            _ => 15,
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
        + compound_matches.len()
        + acronyms.iter().map(|g| g.entries.len()).sum::<usize>();

    Ok(DictionaryLookupResult {
        query: query.to_string(),
        filter: norm_filter.to_string(),
        exact_matches,
        partial_matches,
        compound_matches,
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
    fn freedict_finds_english_and_arabic_words_with_enrichment_and_compounds() {
        let db = Database::open_in_memory().unwrap();
        if !freedict_available() {
            return;
        }
        let queries = ["pay", "play", "and", "البيت", "بداية", "run", "idle", "book", "hello"];
        // Warm pass first (OS page cache + statement behavior)
        for q in queries {
            let _ = lookup(&db, q, "dictionary").unwrap();
        }
        let start = std::time::Instant::now();
        for q in queries {
            let t0 = std::time::Instant::now();
            let res = lookup(&db, q, "dictionary").unwrap();
            let ms = t0.elapsed().as_secs_f64() * 1000.0;
            assert!(res.total_hits > 0, "Expected hits for '{q}', got 0");
            // Ensure placeholder FreeDict text is completely gone
            for group in &res.exact_matches {
                for entry in &group.entries {
                    assert!(
                        !entry.en_definition.contains("FreeDict English–Arabic Lexicon")
                            && !entry.en_definition.contains("FreeDict Arabic–English Lexicon"),
                        "Placeholder leaked for '{q}': {}",
                        entry.en_definition
                    );
                }
            }
            // Ensure partial_matches are single words only
            for pm in &res.partial_matches {
                assert!(
                    !pm.word.contains(' ') && !pm.word.contains('-'),
                    "Compound leaked into partial_matches for '{q}': {}",
                    pm.word
                );
            }
            let ts = std::time::Instant::now();
            let _ = suggest_words_from_freedict(q, 5);
            let sms = ts.elapsed().as_secs_f64() * 1000.0;
            println!(
                "LOOKUP[{q}] (warm={ms:.2}ms, sug={sms:.2}ms): exact_groups={:?} partials={} compounds={:?}",
                res.exact_matches
                    .iter()
                    .map(|g| format!(
                        "{}({})[{}]",
                        g.pos,
                        g.entries.len(),
                        g.entries.first().map(|e| e.phonetics.as_str()).unwrap_or("")
                    ))
                    .collect::<Vec<_>>(),
                res.partial_matches.len(),
                res.compound_matches
                    .iter()
                    .take(5)
                    .map(|c| c.word.as_str())
                    .collect::<Vec<_>>()
            );
            if matches!(q, "pay" | "and" | "البيت" | "idle") {
                let sample = serde_json::json!({
                    "query": res.query,
                    "exact_matches": res.exact_matches,
                    "compound_matches": res.compound_matches.iter().take(4).collect::<Vec<_>>(),
                    "partial_words": res.partial_matches.iter().take(6).map(|p| &p.word).collect::<Vec<_>>(),
                });
                println!("SAMPLE_JSON[{q}]: {}", serde_json::to_string(&sample).unwrap());
            }
        }
        let elapsed_ms = start.elapsed().as_millis();
        println!("9 warm enriched lookups + suggestions took {elapsed_ms} ms");
        assert!(elapsed_ms < 250, "Warm dictionary queries too slow: {elapsed_ms} ms");
    }
}
