use std::collections::BTreeMap;
use rusqlite::params;
use serde::{Deserialize, Serialize};

use crate::db::{AcronymEntry, Database, DictionaryEntry};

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
    let mut exact_map: BTreeMap<String, Vec<DictionaryEntry>> = BTreeMap::new();
    let mut partial_matches: Vec<DictionaryEntry> = Vec::new();
    let mut acronym_map: BTreeMap<String, Vec<AcronymEntry>> = BTreeMap::new();

    db.with_conn(|conn| {
        if norm_filter == "all" || norm_filter == "dictionary" {
            let mut stmt = conn
                .prepare(
                    "SELECT word, phonetics, inflections, pos, en_definition, ar_translation, is_phrase
                     FROM dictionary_fts
                     WHERE lower(word) = ?1
                        OR lower(word) LIKE ?3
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
                if entry.word.to_lowercase() == q_lower {
                    exact_map.entry(entry.pos.clone()).or_default().push(entry);
                } else {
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
                // Exact acronym match gets priority; keep partial matches for broader search
                acronym_map.entry(acr.domain.clone()).or_default().push(acr);
            }
        }

        Ok(())
    })?;

    // Order POS groups nicely: adj, v, n, adv, ...
    let pos_order = |p: &str| -> u8 {
        match p {
            "adj" => 0,
            "v" => 1,
            "n" => 2,
            "adv" => 3,
            "interj" => 4,
            "phrase" => 5,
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
