use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DictionaryEntry {
    pub word: String,
    pub phonetics: String,
    pub inflections: String,
    pub pos: String,
    pub en_definition: String,
    pub ar_translation: String,
    pub is_phrase: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AcronymEntry {
    pub acronym: String,
    pub full_form: String,
    pub domain: String,
    pub ar_meaning: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryItem {
    pub id: i64,
    pub source_hash: String,
    pub source_text: String,
    pub translated_text: String,
    pub source_lang: String,
    pub target_lang: String,
    pub source_type: String,
    pub is_favorite: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlossaryEntry {
    pub id: i64,
    pub term: String,
    pub preferred_translation: String,
    pub case_sensitive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppRuleEntry {
    pub id: i64,
    pub process_name: String,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeybindingEntry {
    pub action_id: String,
    pub shortcut: String,
    pub default_shortcut: String,
}

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open_default() -> Result<Self, String> {
        let dir = app_data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let db_path = dir.join("hint.db");
        Self::open_path(db_path)
    }

    pub fn open_path(path: PathBuf) -> Result<Self, String> {
        let conn = Connection::open(path).map_err(|e| format!("Failed to open SQLite DB: {e}"))?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init_schema()?;
        db.seed_if_empty()?;
        Ok(db)
    }

    #[cfg(test)]
    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("Failed to open in-memory SQLite DB: {e}"))?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.init_schema()?;
        db.seed_if_empty()?;
        Ok(db)
    }

    pub fn with_conn<T, F>(&self, f: F) -> Result<T, String>
    where
        F: FnOnce(&Connection) -> Result<T, String>,
    {
        let guard = self.conn.lock().map_err(|e| format!("DB lock poisoned: {e}"))?;
        f(&guard)
    }

    fn init_schema(&self) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute_batch(
                "
                PRAGMA journal_mode = WAL;
                PRAGMA synchronous = NORMAL;

                CREATE VIRTUAL TABLE IF NOT EXISTS dictionary_fts USING fts5(
                    word, phonetics, inflections, pos, en_definition, ar_translation, is_phrase
                );

                CREATE VIRTUAL TABLE IF NOT EXISTS acronyms_fts USING fts5(
                    acronym, full_form, domain, ar_meaning, description
                );

                CREATE TABLE IF NOT EXISTS translation_history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    source_hash TEXT NOT NULL,
                    source_text TEXT NOT NULL,
                    translated_text TEXT NOT NULL,
                    source_lang TEXT NOT NULL,
                    target_lang TEXT NOT NULL,
                    source_type TEXT NOT NULL,
                    is_favorite BOOLEAN DEFAULT 0,
                    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
                );
                CREATE INDEX IF NOT EXISTS idx_history_hash ON translation_history(source_hash, target_lang);

                CREATE TABLE IF NOT EXISTS custom_glossary (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    term TEXT UNIQUE NOT NULL,
                    preferred_translation TEXT NOT NULL,
                    case_sensitive BOOLEAN DEFAULT 0
                );

                CREATE TABLE IF NOT EXISTS app_rules (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    process_name TEXT UNIQUE NOT NULL,
                    mode TEXT NOT NULL CHECK(mode IN ('allow', 'block', 'code_only'))
                );

                CREATE TABLE IF NOT EXISTS keybindings (
                    action_id TEXT PRIMARY KEY,
                    shortcut TEXT NOT NULL,
                    default_shortcut TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS app_settings (
                    key TEXT PRIMARY KEY,
                    value TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS user_unigrams (
                    word_norm TEXT PRIMARY KEY,
                    display_word TEXT NOT NULL,
                    count INTEGER NOT NULL DEFAULT 1,
                    last_used INTEGER NOT NULL
                );
                CREATE INDEX IF NOT EXISTS idx_user_unigrams_norm ON user_unigrams(word_norm, count DESC);

                CREATE TABLE IF NOT EXISTS user_bigrams (
                    prev_norm TEXT NOT NULL,
                    next_norm TEXT NOT NULL,
                    display_next TEXT NOT NULL,
                    count INTEGER NOT NULL DEFAULT 1,
                    last_used INTEGER NOT NULL,
                    PRIMARY KEY (prev_norm, next_norm)
                );
                CREATE INDEX IF NOT EXISTS idx_user_bigrams_prev ON user_bigrams(prev_norm, count DESC);

                CREATE TABLE IF NOT EXISTS user_trigrams (
                    prev2_norm TEXT NOT NULL,
                    prev1_norm TEXT NOT NULL,
                    next_norm TEXT NOT NULL,
                    display_next TEXT NOT NULL,
                    count INTEGER NOT NULL DEFAULT 1,
                    last_used INTEGER NOT NULL,
                    PRIMARY KEY (prev2_norm, prev1_norm, next_norm)
                );
                CREATE INDEX IF NOT EXISTS idx_user_trigrams_ctx ON user_trigrams(prev2_norm, prev1_norm, count DESC);
                ",
            )
            .map_err(|e| format!("Failed initializing schema: {e}"))?;
            Ok(())
        })
    }

    fn seed_if_empty(&self) -> Result<(), String> {
        self.with_conn(|conn| {
            let dict_count: i64 = conn
                .query_row("SELECT COUNT(*) FROM dictionary_fts", [], |r| r.get(0))
                .unwrap_or(0);
            if dict_count == 0 {
                seed_dictionary(conn)?;
            } else {
                ensure_extra_greetings(conn)?;
                ensure_labeled_inflections(conn)?;
            }

            let acr_count: i64 = conn
                .query_row("SELECT COUNT(*) FROM acronyms_fts", [], |r| r.get(0))
                .unwrap_or(0);
            if acr_count == 0 {
                seed_acronyms(conn)?;
            }

            let kb_count: i64 = conn
                .query_row("SELECT COUNT(*) FROM keybindings", [], |r| r.get(0))
                .unwrap_or(0);
            if kb_count == 0 {
                let defaults = [
                    ("instant_translate", "Alt+Q"),
                    ("ocr_capture", "Ctrl+Shift+O"),
                    ("toggle_window", "Ctrl+Alt+H"),
                    ("toggle_typing", "Ctrl+Shift+T"),
                ];
                for (id, shortcut) in defaults {
                    conn.execute(
                        "INSERT OR IGNORE INTO keybindings (action_id, shortcut, default_shortcut) VALUES (?1, ?2, ?2)",
                        params![id, shortcut],
                    )
                    .map_err(|e| format!("Failed seeding keybinding: {e}"))?;
                }
            }

            let rules_count: i64 = conn
                .query_row("SELECT COUNT(*) FROM app_rules", [], |r| r.get(0))
                .unwrap_or(0);
            if rules_count == 0 {
                let rules = [
                    ("code.exe", "code_only"),
                    ("devenv.exe", "code_only"),
                    ("WindowsTerminal.exe", "code_only"),
                    ("wt.exe", "code_only"),
                    ("idea64.exe", "code_only"),
                    ("KeePass.exe", "block"),
                ];
                for (proc_name, mode) in rules {
                    conn.execute(
                        "INSERT OR IGNORE INTO app_rules (process_name, mode) VALUES (?1, ?2)",
                        params![proc_name, mode],
                    )
                    .map_err(|e| format!("Failed seeding app rule: {e}"))?;
                }
            }

            Ok(())
        })
    }

    pub fn lookup_cache(&self, source_text: &str, target_lang: &str) -> Result<Option<HistoryItem>, String> {
        let hash = compute_hash(source_text);
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare(
                    "SELECT id, source_hash, source_text, translated_text, source_lang, target_lang, source_type, is_favorite, created_at
                     FROM translation_history
                     WHERE source_hash = ?1 AND target_lang = ?2
                     ORDER BY id DESC LIMIT 1",
                )
                .map_err(|e| e.to_string())?;
            let mut rows = stmt
                .query(params![hash, target_lang])
                .map_err(|e| e.to_string())?;
            if let Some(row) = rows.next().map_err(|e| e.to_string())? {
                Ok(Some(row_to_history(row).map_err(|e| e.to_string())?))
            } else {
                Ok(None)
            }
        })
    }

    pub fn insert_history(
        &self,
        source_text: &str,
        translated_text: &str,
        source_lang: &str,
        target_lang: &str,
        source_type: &str,
    ) -> Result<HistoryItem, String> {
        let hash = compute_hash(source_text);
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO translation_history (source_hash, source_text, translated_text, source_lang, target_lang, source_type)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![hash, source_text, translated_text, source_lang, target_lang, source_type],
            )
            .map_err(|e| format!("Failed inserting history: {e}"))?;
            let id = conn.last_insert_rowid();
            let mut stmt = conn
                .prepare(
                    "SELECT id, source_hash, source_text, translated_text, source_lang, target_lang, source_type, is_favorite, created_at
                     FROM translation_history WHERE id = ?1",
                )
                .map_err(|e| e.to_string())?;
            stmt.query_row(params![id], row_to_history)
                .map_err(|e| e.to_string())
        })
    }

    pub fn list_history(
        &self,
        query: Option<&str>,
        favorites_only: bool,
        source_type: Option<&str>,
        limit: usize,
    ) -> Result<Vec<HistoryItem>, String> {
        self.with_conn(|conn| {
            let mut sql = String::from(
                "SELECT id, source_hash, source_text, translated_text, source_lang, target_lang, source_type, is_favorite, created_at
                 FROM translation_history WHERE 1=1",
            );
            let mut params_vec: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
            if favorites_only {
                sql.push_str(" AND is_favorite = 1");
            }
            if let Some(st) = source_type {
                if !st.is_empty() && st != "all" {
                    sql.push_str(" AND source_type = ?");
                    params_vec.push(Box::new(st.to_string()));
                }
            }
            if let Some(q) = query {
                let q = q.trim();
                if !q.is_empty() {
                    sql.push_str(" AND (source_text LIKE ? OR translated_text LIKE ?)");
                    let like = format!("%{q}%");
                    params_vec.push(Box::new(like.clone()));
                    params_vec.push(Box::new(like));
                }
            }
            sql.push_str(" ORDER BY id DESC LIMIT ?");
            params_vec.push(Box::new(limit.min(500) as i64));

            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let refs: Vec<&dyn rusqlite::ToSql> = params_vec.iter().map(|b| b.as_ref()).collect();
            let rows = stmt
                .query_map(refs.as_slice(), row_to_history)
                .map_err(|e| e.to_string())?;
            let mut items = Vec::new();
            for r in rows {
                items.push(r.map_err(|e| e.to_string())?);
            }
            Ok(items)
        })
    }

    pub fn toggle_favorite(&self, id: i64) -> Result<bool, String> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE translation_history SET is_favorite = CASE WHEN is_favorite = 1 THEN 0 ELSE 1 END WHERE id = ?1",
                params![id],
            )
            .map_err(|e| e.to_string())?;
            let fav: bool = conn
                .query_row(
                    "SELECT is_favorite FROM translation_history WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .unwrap_or(false);
            Ok(fav)
        })
    }

    pub fn delete_history_item(&self, id: i64) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM translation_history WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn clear_history(&self, keep_favorites: bool, source_type: Option<&str>) -> Result<(), String> {
        self.with_conn(|conn| {
            match source_type.unwrap_or("all") {
                "favorites" => {
                    conn.execute("DELETE FROM translation_history WHERE is_favorite = 1", [])
                        .map_err(|e| e.to_string())?;
                }
                "popup" | "pane" | "ocr" | "doc" => {
                    let st = source_type.unwrap_or("");
                    if keep_favorites {
                        conn.execute(
                            "DELETE FROM translation_history WHERE source_type = ?1 AND is_favorite = 0",
                            params![st],
                        )
                        .map_err(|e| e.to_string())?;
                    } else {
                        conn.execute(
                            "DELETE FROM translation_history WHERE source_type = ?1",
                            params![st],
                        )
                        .map_err(|e| e.to_string())?;
                    }
                }
                _ => {
                    if keep_favorites {
                        conn.execute("DELETE FROM translation_history WHERE is_favorite = 0", [])
                            .map_err(|e| e.to_string())?;
                    } else {
                        conn.execute("DELETE FROM translation_history", [])
                            .map_err(|e| e.to_string())?;
                    }
                }
            }
            Ok(())
        })
    }

    pub fn list_glossary(&self) -> Result<Vec<GlossaryEntry>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, term, preferred_translation, case_sensitive FROM custom_glossary ORDER BY term ASC")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(GlossaryEntry {
                        id: r.get(0)?,
                        term: r.get(1)?,
                        preferred_translation: r.get(2)?,
                        case_sensitive: r.get::<_, i64>(3)? != 0,
                    })
                })
                .map_err(|e| e.to_string())?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| e.to_string())?);
            }
            Ok(out)
        })
    }

    pub fn upsert_glossary(&self, term: &str, preferred_translation: &str, case_sensitive: bool) -> Result<GlossaryEntry, String> {
        let term = term.trim();
        let preferred_translation = preferred_translation.trim();
        if term.is_empty() {
            return Err("Glossary term cannot be empty".into());
        }
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO custom_glossary (term, preferred_translation, case_sensitive)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(term) DO UPDATE SET preferred_translation = excluded.preferred_translation, case_sensitive = excluded.case_sensitive",
                params![term, preferred_translation, if case_sensitive { 1 } else { 0 }],
            )
            .map_err(|e| e.to_string())?;
            conn.query_row(
                "SELECT id, term, preferred_translation, case_sensitive FROM custom_glossary WHERE term = ?1",
                params![term],
                |r| {
                    Ok(GlossaryEntry {
                        id: r.get(0)?,
                        term: r.get(1)?,
                        preferred_translation: r.get(2)?,
                        case_sensitive: r.get::<_, i64>(3)? != 0,
                    })
                },
            )
            .map_err(|e| e.to_string())
        })
    }

    pub fn delete_glossary(&self, id: i64) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM custom_glossary WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn list_app_rules(&self) -> Result<Vec<AppRuleEntry>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT id, process_name, mode FROM app_rules ORDER BY process_name ASC")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(AppRuleEntry {
                        id: r.get(0)?,
                        process_name: r.get(1)?,
                        mode: r.get(2)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| e.to_string())?);
            }
            Ok(out)
        })
    }

    pub fn upsert_app_rule(&self, process_name: &str, mode: &str) -> Result<AppRuleEntry, String> {
        let proc_name = process_name.trim();
        if proc_name.is_empty() {
            return Err("Process name cannot be empty".into());
        }
        if !matches!(mode, "allow" | "block" | "code_only") {
            return Err(format!("Invalid app rule mode: {mode}"));
        }
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO app_rules (process_name, mode)
                 VALUES (?1, ?2)
                 ON CONFLICT(process_name) DO UPDATE SET mode = excluded.mode",
                params![proc_name, mode],
            )
            .map_err(|e| e.to_string())?;
            conn.query_row(
                "SELECT id, process_name, mode FROM app_rules WHERE process_name = ?1",
                params![proc_name],
                |r| {
                    Ok(AppRuleEntry {
                        id: r.get(0)?,
                        process_name: r.get(1)?,
                        mode: r.get(2)?,
                    })
                },
            )
            .map_err(|e| e.to_string())
        })
    }

    pub fn delete_app_rule(&self, id: i64) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute("DELETE FROM app_rules WHERE id = ?1", params![id])
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn list_keybindings(&self) -> Result<Vec<KeybindingEntry>, String> {
        self.with_conn(|conn| {
            let mut stmt = conn
                .prepare("SELECT action_id, shortcut, default_shortcut FROM keybindings ORDER BY action_id ASC")
                .map_err(|e| e.to_string())?;
            let rows = stmt
                .query_map([], |r| {
                    Ok(KeybindingEntry {
                        action_id: r.get(0)?,
                        shortcut: r.get(1)?,
                        default_shortcut: r.get(2)?,
                    })
                })
                .map_err(|e| e.to_string())?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row.map_err(|e| e.to_string())?);
            }
            Ok(out)
        })
    }

    pub fn set_keybinding(&self, action_id: &str, shortcut: &str) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE keybindings SET shortcut = ?1 WHERE action_id = ?2",
                params![shortcut.trim(), action_id],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    pub fn reset_keybinding(&self, action_id: Option<&str>) -> Result<Vec<KeybindingEntry>, String> {
        self.with_conn(|conn| {
            if let Some(id) = action_id {
                conn.execute(
                    "UPDATE keybindings SET shortcut = default_shortcut WHERE action_id = ?1",
                    params![id],
                )
                .map_err(|e| e.to_string())?;
            } else {
                conn.execute("UPDATE keybindings SET shortcut = default_shortcut", [])
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        })?;
        self.list_keybindings()
    }

    pub fn load_shortcuts_config(&self) -> crate::shortcuts::GlobalShortcutsConfig {
        let mut cfg = crate::shortcuts::GlobalShortcutsConfig::default();
        if let Ok(list) = self.list_keybindings() {
            for kb in list {
                match kb.action_id.as_str() {
                    "instant_translate" => cfg.instant_translate = kb.shortcut,
                    "ocr_capture" => cfg.ocr_capture = kb.shortcut,
                    "toggle_window" => cfg.toggle_window = kb.shortcut,
                    "toggle_typing" => cfg.toggle_typing = kb.shortcut,
                    _ => {}
                }
            }
        }
        cfg
    }

    pub fn get_setting(&self, key: &str) -> Option<String> {
        self.with_conn(|conn| {
            let val = conn
                .query_row(
                    "SELECT value FROM app_settings WHERE key = ?1",
                    params![key],
                    |r| r.get(0),
                )
                .ok();
            Ok(val)
        })
        .ok()
        .flatten()
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }

    /// Learns a clean word and its preceding 1-word / 2-word context locally in SQLite
    /// for phone-keyboard-grade adaptive prediction.
    pub fn record_typed_word(
        &self,
        prev2: Option<&str>,
        prev1: Option<&str>,
        word: &str,
    ) -> Result<(), String> {
        let disp = word.trim();
        let char_len = disp.chars().count();
        if !(2..=36).contains(&char_len) {
            return Ok(());
        }
        // Skip digits and code-like tokens so we don't pollute personal vocabulary
        if disp.chars().any(|c| {
            c.is_ascii_digit()
                || matches!(
                    c,
                    '{' | '}' | ';' | '(' | ')' | '[' | ']' | '/' | '\\' | '=' | '<' | '>' | ':' | '@'
                )
        }) {
            return Ok(());
        }
        let norm = crate::dictionary::normalize_for_search(disp);
        if norm.chars().count() < 2 {
            return Ok(());
        }
        let now_ts = chrono::Utc::now().timestamp();

        let p1_norm = prev1
            .map(crate::dictionary::normalize_for_search)
            .filter(|s| s.chars().count() >= 2 && s.chars().count() <= 36);
        let p2_norm = prev2
            .map(crate::dictionary::normalize_for_search)
            .filter(|s| s.chars().count() >= 2 && s.chars().count() <= 36);

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO user_unigrams (word_norm, display_word, count, last_used)
                 VALUES (?1, ?2, 1, ?3)
                 ON CONFLICT(word_norm) DO UPDATE SET
                    count = count + 1,
                    display_word = excluded.display_word,
                    last_used = excluded.last_used",
                params![norm, disp, now_ts],
            )
            .map_err(|e| e.to_string())?;

            if let Some(ref p1) = p1_norm {
                conn.execute(
                    "INSERT INTO user_bigrams (prev_norm, next_norm, display_next, count, last_used)
                     VALUES (?1, ?2, ?3, 1, ?4)
                     ON CONFLICT(prev_norm, next_norm) DO UPDATE SET
                        count = count + 1,
                        display_next = excluded.display_next,
                        last_used = excluded.last_used",
                    params![p1, norm, disp, now_ts],
                )
                .map_err(|e| e.to_string())?;

                if let Some(ref p2) = p2_norm {
                    conn.execute(
                        "INSERT INTO user_trigrams (prev2_norm, prev1_norm, next_norm, display_next, count, last_used)
                         VALUES (?1, ?2, ?3, ?4, 1, ?5)
                         ON CONFLICT(prev2_norm, prev1_norm, next_norm) DO UPDATE SET
                            count = count + 1,
                            display_next = excluded.display_next,
                            last_used = excluded.last_used",
                        params![p2, p1, norm, disp, now_ts],
                    )
                    .map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        })
    }

    /// Queries personal trigrams -> bigrams -> unigrams (supports empty `prefix` right after Space
    /// as well as non-empty prefix completion).
    pub fn suggest_personal_words(
        &self,
        prev2: Option<&str>,
        prev1: Option<&str>,
        prefix: &str,
        limit: usize,
    ) -> Vec<String> {
        let norm_prefix = crate::dictionary::normalize_for_search(prefix);
        let p1_norm = prev1
            .map(crate::dictionary::normalize_for_search)
            .filter(|s| !s.is_empty());
        let p2_norm = prev2
            .map(crate::dictionary::normalize_for_search)
            .filter(|s| !s.is_empty());

        if norm_prefix.is_empty() && p1_norm.is_none() {
            return Vec::new();
        }
        let upper = if norm_prefix.is_empty() {
            String::new()
        } else {
            crate::dictionary::prefix_upper_bound(&norm_prefix)
        };

        self.with_conn(|conn| {
            let mut out: Vec<String> = Vec::new();
            let mut seen = std::collections::HashSet::new();
            let lim = (limit * 2).max(6) as i64;

            // 1. Trigrams (prev2 + prev1 -> next)
            if let (Some(ref p2), Some(ref p1)) = (&p2_norm, &p1_norm) {
                let mut rows_vec: Vec<String> = Vec::new();
                if norm_prefix.is_empty() {
                    if let Ok(mut stmt) = conn.prepare(
                        "SELECT display_next FROM user_trigrams
                         WHERE prev2_norm = ?1 AND prev1_norm = ?2
                         ORDER BY count DESC, last_used DESC LIMIT ?3",
                    ) {
                        if let Ok(rows) = stmt.query_map(params![p2, p1, lim], |r| r.get::<_, String>(0)) {
                            rows_vec.extend(rows.flatten());
                        }
                    }
                } else if let Ok(mut stmt) = conn.prepare(
                    "SELECT display_next FROM user_trigrams
                     WHERE prev2_norm = ?1 AND prev1_norm = ?2 AND next_norm >= ?3 AND next_norm < ?4
                     ORDER BY count DESC, last_used DESC LIMIT ?5",
                ) {
                    if let Ok(rows) = stmt.query_map(params![p2, p1, norm_prefix, upper, lim], |r| r.get::<_, String>(0)) {
                        rows_vec.extend(rows.flatten());
                    }
                }
                for w in rows_vec {
                    let key = crate::dictionary::normalize_for_search(&w);
                    if seen.insert(key) {
                        out.push(w);
                        if out.len() >= limit {
                            return Ok(out);
                        }
                    }
                }
            }

            // 2. Bigrams (prev1 -> next)
            if let Some(ref p1) = p1_norm {
                let mut rows_vec: Vec<String> = Vec::new();
                if norm_prefix.is_empty() {
                    if let Ok(mut stmt) = conn.prepare(
                        "SELECT display_next FROM user_bigrams
                         WHERE prev_norm = ?1
                         ORDER BY count DESC, last_used DESC LIMIT ?2",
                    ) {
                        if let Ok(rows) = stmt.query_map(params![p1, lim], |r| r.get::<_, String>(0)) {
                            rows_vec.extend(rows.flatten());
                        }
                    }
                } else if let Ok(mut stmt) = conn.prepare(
                    "SELECT display_next FROM user_bigrams
                     WHERE prev_norm = ?1 AND next_norm >= ?2 AND next_norm < ?3
                     ORDER BY count DESC, last_used DESC LIMIT ?4",
                ) {
                    if let Ok(rows) = stmt.query_map(params![p1, norm_prefix, upper, lim], |r| r.get::<_, String>(0)) {
                        rows_vec.extend(rows.flatten());
                    }
                }
                for w in rows_vec {
                    let key = crate::dictionary::normalize_for_search(&w);
                    if seen.insert(key) {
                        out.push(w);
                        if out.len() >= limit {
                            return Ok(out);
                        }
                    }
                }
            }

            // 3. Unigrams (only when user typed a prefix)
            if !norm_prefix.is_empty() {
                let mut rows_vec: Vec<String> = Vec::new();
                if let Ok(mut stmt) = conn.prepare(
                    "SELECT display_word FROM user_unigrams
                     WHERE word_norm >= ?1 AND word_norm < ?2
                     ORDER BY count DESC, last_used DESC LIMIT ?3",
                ) {
                    if let Ok(rows) = stmt.query_map(params![norm_prefix, upper, lim], |r| r.get::<_, String>(0)) {
                        rows_vec.extend(rows.flatten());
                    }
                }
                for w in rows_vec {
                    let key = crate::dictionary::normalize_for_search(&w);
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

    pub fn learned_typing_stats(&self) -> (usize, usize) {
        self.with_conn(|conn| {
            let unigrams: i64 = conn
                .query_row("SELECT COUNT(*) FROM user_unigrams", [], |r| r.get(0))
                .unwrap_or(0);
            let bigrams: i64 = conn
                .query_row("SELECT COUNT(*) FROM user_bigrams", [], |r| r.get(0))
                .unwrap_or(0);
            let trigrams: i64 = conn
                .query_row("SELECT COUNT(*) FROM user_trigrams", [], |r| r.get(0))
                .unwrap_or(0);
            Ok((unigrams.max(0) as usize, (bigrams + trigrams).max(0) as usize))
        })
        .unwrap_or((0, 0))
    }

    pub fn clear_learned_typing(&self) -> Result<(), String> {
        self.with_conn(|conn| {
            conn.execute_batch(
                "DELETE FROM user_unigrams;
                 DELETE FROM user_bigrams;
                 DELETE FROM user_trigrams;",
            )
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }
}

pub fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("Hint");
        }
    }
    PathBuf::from(".").join("Hint")
}

pub fn compute_hash(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.trim().as_bytes());
    hex::encode(hasher.finalize())
}

fn row_to_history(row: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryItem> {
    Ok(HistoryItem {
        id: row.get(0)?,
        source_hash: row.get(1)?,
        source_text: row.get(2)?,
        translated_text: row.get(3)?,
        source_lang: row.get(4)?,
        target_lang: row.get(5)?,
        source_type: row.get(6)?,
        is_favorite: row.get::<_, i64>(7)? != 0,
        created_at: row.get(8)?,
    })
}

fn seed_dictionary(conn: &Connection) -> Result<(), String> {
    let entries: &[(&str, &str, &str, &str, &str, &str, &str)] = &[
        // idle + collocations/related
        ("idle", "/ˈaɪ.dəl/", "comp:idler|sup:idlest", "adj", "not active or in use; avoiding work or lazy", "خامل، عاطل، كسول، ساكن", "0"),
        ("idle", "/ˈaɪ.dəl/", "v2:idled|v3:idled|ing:idling|s3:idles", "v", "to spend time doing nothing; to run an engine slowly in neutral", "يتكاسل، يمضي الوقت بلا عمل، يعمل بسرعة منخفضة (للمحرك)", "0"),
        ("idle", "/ˈaɪ.dəl/", "pl:idles", "n", "the state of an engine or system running without doing useful work", "وضع الخمول، الدوران البطيء", "0"),
        ("idle talk", "/ˈaɪ.dəl tɔːk/", "", "phrase", "unimportant conversation or gossip", "كلام فارغ، لغو، ثرثرة", "1"),
        ("idle away", "/ˈaɪ.dəl əˈweɪ/", "v2:idled away|v3:idled away", "phrase", "to waste time doing nothing useful", "يضيع الوقت في الكسل", "1"),
        ("idler", "/ˈaɪd.lər/", "pl:idlers", "n", "a person who avoids work or wastes time", "متسكع، كسول، مضيع للوقت", "0"),
        ("idly", "/ˈaɪd.li/", "", "adv", "in a lazy way or without a particular purpose", "بكسل، بخمول، بلا هدف", "0"),
        // run + collocations
        ("run", "/rʌn/", "v2:ran|v3:run|ing:running|s3:runs", "v", "to move swiftly on foot; to execute a program; to operate or manage", "يجري، يركض، يشغّل (برنامجاً)، يدير", "0"),
        ("run", "/rʌn/", "pl:runs", "n", "an act of running; a continuous sequence or execution", "جري، تشغيل، شوط، سلسلة", "0"),
        ("run out", "/rʌn aʊt/", "v2:ran out|v3:run out", "phrase", "to use up a supply so that none is left", "ينفد، ينتهي", "1"),
        ("run into", "/rʌn ˈɪn.tuː/", "v2:ran into|v3:run into", "phrase", "to meet someone by chance; to encounter a problem", "يصادف، يواجه مشكلة", "1"),
        // hint
        ("hint", "/hɪnt/", "pl:hints", "n", "a slight or indirect indication or suggestion", "تلميح، إشارة، نصيحة خفيفة", "0"),
        ("hint", "/hɪnt/", "v2:hinted|v3:hinted|ing:hinting|s3:hints", "v", "to suggest or indicate something indirectly", "يلمّح، يشير بشكل غير مباشر", "0"),
        ("take a hint", "/teɪk ə hɪnt/", "v2:took a hint|v3:taken a hint", "phrase", "to understand an indirect suggestion", "يفهم التلميح", "1"),
        // translate
        ("translate", "/trænzˈleɪt/", "v2:translated|v3:translated|ing:translating|s3:translates", "v", "to express the sense of words or text in another language", "يترجم، ينقل المعنى إلى لغة أخرى", "0"),
        ("translation", "/trænzˈleɪ.ʃən/", "pl:translations", "n", "the process of translating text or speech from one language to another", "ترجمة، نص مترجم", "0"),
        ("translator", "/trænzˈleɪ.tər/", "pl:translators", "n", "a person or program that translates from one language into another", "مترجم", "0"),
        // code + collocations
        ("code", "/koʊd/", "pl:codes", "n", "instructions written in a programming language; a system of symbols or rules", "شيفرة برمجية، كود، رمز، قانون", "0"),
        ("code", "/koʊd/", "v2:coded|v3:coded|ing:coding|s3:codes", "v", "to write computer programs; to convert into a code", "يبرمج، يكتب كوداً، يرمّز", "0"),
        ("source code", "/sɔːrs koʊd/", "", "phrase", "human-readable instructions written by a programmer", "الشيفرة المصدرية، الكود المصدري", "1"),
        ("code review", "/koʊd rɪˈvjuː/", "", "phrase", "systematic examination of computer source code", "مراجعة الكود البرمجي", "1"),
        // light / smart / fast / word / book
        ("light", "/laɪt/", "pl:lights", "n", "electromagnetic radiation visible to the eye; illumination", "ضوء، نور، مصباح", "0"),
        ("light", "/laɪt/", "comp:lighter|sup:lightest", "adj", "not heavy; easy to use; pale in color", "خفيف، فاتح (للون)، سهل", "0"),
        ("smart", "/smɑːrt/", "comp:smarter|sup:smartest", "adj", "intelligent, quick-witted; equipped with automated technology", "ذكي، متطور، أنيق", "0"),
        ("fast", "/fæst/", "comp:faster|sup:fastest", "adj", "moving or capable of moving at high speed", "سريع، خاطف", "0"),
        ("fast", "/fæst/", "v2:fasted|v3:fasted|ing:fasting|s3:fasts", "v", "to abstain from food or drink", "يصوم", "0"),
        ("word", "/wɜːrd/", "pl:words", "n", "a single distinct meaningful element of speech or writing", "كلمة، لفظ، وعد", "0"),
        ("book", "/bʊk/", "pl:books", "n", "a written or printed work consisting of pages", "كتاب، مؤلَّف", "0"),
        ("book", "/bʊk/", "v2:booked|v3:booked|ing:booking|s3:books", "v", "to reserve a ticket, room, or seat", "يحجز", "0"),
        ("play", "/pleɪ/", "v2:played|v3:played|ing:playing|s3:plays", "v", "to engage in activity for enjoyment; to perform on an instrument", "يلعب، يشغّل (مقطعاً)، يعزف", "0"),
        ("play", "/pleɪ/", "pl:plays", "n", "a dramatic work performed on stage; recreational activity", "مسرحية، لعب", "0"),
        ("set", "/set/", "v2:set|v3:set|ing:setting|s3:sets", "v", "to put or place in a specified position; to configure", "يضبط، يعيّن، يضع، يهيّئ", "0"),
        ("set", "/set/", "pl:sets", "n", "a collection of related items; a mathematical collection", "مجموعة، طقم", "0"),
        // Arabic entries for bidirectional lookup
        ("مرحبا", "", "ترحيب", "interj", "a greeting used to welcome someone", "hello, welcome, hi", "0"),
        ("هلا", "", "أهلاً، يا هلا", "interj", "an informal Arabic greeting", "hi, hello, welcome", "0"),
        ("أهلا", "", "أهلاً وسهلاً", "interj", "a friendly Arabic greeting", "welcome, hello", "0"),
        ("شكرا", "", "شكراً جزيلاً", "interj", "an expression of gratitude", "thank you, thanks", "0"),
        ("صباح الخير", "", "", "phrase", "a morning greeting", "good morning", "1"),
        ("مساء الخير", "", "", "phrase", "an evening greeting", "good evening", "1"),
        ("السلام عليكم", "", "", "phrase", "a traditional Arabic greeting meaning peace be upon you", "peace be upon you, hello", "1"),
        ("خامل", "", "خمول", "adj", "inactive, lazy, or idle", "idle, inactive, sluggish", "0"),
        ("ترجمة", "", "ترجمات", "n", "rendering text from one language into another", "translation", "0"),
        ("تلميح", "", "تلميحات", "n", "an indirect indication or tip", "hint, clue, tip", "0"),
        ("كود", "", "أكواد", "n", "source code or programming instructions", "code, source code", "0"),
        ("ذكي", "", "أذكياء", "adj", "intelligent or clever", "smart, intelligent, clever", "0"),
    ];

    for (word, phonetics, inflections, pos, en_def, ar_tr, is_phrase) in entries {
        conn.execute(
            "INSERT INTO dictionary_fts (word, phonetics, inflections, pos, en_definition, ar_translation, is_phrase)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![word, phonetics, inflections, pos, en_def, ar_tr, is_phrase],
        )
        .map_err(|e| format!("Failed seeding dictionary entry: {e}"))?;
    }
    Ok(())
}

fn ensure_extra_greetings(conn: &Connection) -> Result<(), String> {
    let extras: &[(&str, &str, &str, &str, &str, &str, &str)] = &[
        ("هلا", "", "أهلاً، يا هلا", "interj", "an informal Arabic greeting", "hi, hello, welcome", "0"),
        ("أهلا", "", "أهلاً وسهلاً", "interj", "a friendly Arabic greeting", "welcome, hello", "0"),
        ("شكرا", "", "شكراً جزيلاً", "interj", "an expression of gratitude", "thank you, thanks", "0"),
        ("صباح الخير", "", "", "phrase", "a morning greeting", "good morning", "1"),
        ("مساء الخير", "", "", "phrase", "an evening greeting", "good evening", "1"),
        ("السلام عليكم", "", "", "phrase", "a traditional Arabic greeting meaning peace be upon you", "peace be upon you, hello", "1"),
    ];
    for (word, phonetics, inflections, pos, en_def, ar_tr, is_phrase) in extras {
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM dictionary_fts WHERE word = ?1",
                params![word],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            conn.execute(
                "INSERT INTO dictionary_fts (word, phonetics, inflections, pos, en_definition, ar_translation, is_phrase)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![word, phonetics, inflections, pos, en_def, ar_tr, is_phrase],
            )
            .map_err(|e| format!("Failed inserting extra dictionary greeting: {e}"))?;
        }
    }
    Ok(())
}

fn ensure_labeled_inflections(conn: &Connection) -> Result<(), String> {
    let updates: &[(&str, &str, &str)] = &[
        ("idle", "adj", "comp:idler|sup:idlest"),
        ("idle", "v", "v2:idled|v3:idled|ing:idling|s3:idles"),
        ("idle", "n", "pl:idles"),
        ("idler", "n", "pl:idlers"),
        ("run", "v", "v2:ran|v3:run|ing:running|s3:runs"),
        ("run", "n", "pl:runs"),
        ("hint", "n", "pl:hints"),
        ("hint", "v", "v2:hinted|v3:hinted|ing:hinting|s3:hints"),
        ("translate", "v", "v2:translated|v3:translated|ing:translating|s3:translates"),
        ("translation", "n", "pl:translations"),
        ("translator", "n", "pl:translators"),
        ("code", "n", "pl:codes"),
        ("code", "v", "v2:coded|v3:coded|ing:coding|s3:codes"),
        ("light", "n", "pl:lights"),
        ("light", "adj", "comp:lighter|sup:lightest"),
        ("smart", "adj", "comp:smarter|sup:smartest"),
        ("fast", "adj", "comp:faster|sup:fastest"),
        ("fast", "v", "v2:fasted|v3:fasted|ing:fasting|s3:fasts"),
        ("word", "n", "pl:words"),
        ("book", "n", "pl:books"),
        ("book", "v", "v2:booked|v3:booked|ing:booking|s3:books"),
        ("play", "v", "v2:played|v3:played|ing:playing|s3:plays"),
        ("play", "n", "pl:plays"),
        ("set", "v", "v2:set|v3:set|ing:setting|s3:sets"),
        ("set", "n", "pl:sets"),
    ];
    for (word, pos, labeled) in updates {
        let _ = conn.execute(
            "UPDATE dictionary_fts SET inflections = ?3 WHERE word = ?1 AND pos = ?2",
            params![word, pos, labeled],
        );
    }
    Ok(())
}

fn seed_acronyms(conn: &Connection) -> Result<(), String> {
    let acronyms: &[(&str, &str, &str, &str, &str)] = &[
        // Tech / Software
        ("API", "Application Programming Interface", "tech", "واجهة برمجة التطبيقات", "A set of rules allowing software applications to communicate with each other."),
        ("CLI", "Command-Line Interface", "tech", "واجهة سطر الأوامر", "A text-based interface for interacting with software and operating systems."),
        ("REST", "Representational State Transfer", "tech", "نقل الحالة التمثيلية", "An architectural style for designing networked APIs over HTTP."),
        ("ORM", "Object-Relational Mapping", "tech", "ربط الكائنات بالعلاقات", "A technique converting data between incompatible type systems in databases."),
        ("DRY", "Don't Repeat Yourself", "tech", "لا تكرر نفسك", "A software principle aimed at reducing repetition of patterns and logic."),
        ("CI/CD", "Continuous Integration / Continuous Delivery", "tech", "التكامل المستمر والتسليم المستمر", "Automated software build, test, and deployment practices."),
        ("DOM", "Document Object Model", "tech", "نموذج كائن المستند", "A programming interface for HTML and XML documents."),
        ("SDK", "Software Development Kit", "tech", "حزمة تطوير البرمجيات", "A collection of software tools and libraries for building applications."),
        // Medical / Health
        ("MRI", "Magnetic Resonance Imaging", "medical", "التصوير بالرنين المغناطيسي", "A medical imaging technique using magnetic fields and radio waves."),
        ("ICU", "Intensive Care Unit", "medical", "وحدة العناية المركزة", "A specialized hospital department providing critical care medicine."),
        ("BPM", "Beats Per Minute", "medical", "نبضة في الدقيقة", "A measurement of heart rate (and also tempo in music)."),
        ("ECG", "Electrocardiogram", "medical", "تخطيط كهربائية القلب", "A test measuring the electrical activity of the heart."),
        ("CPR", "Cardiopulmonary Resuscitation", "medical", "الإنعاش القلبي الرئوي", "An emergency lifesaving procedure performed when the heart stops beating."),
        ("WHO", "World Health Organization", "medical", "منظمة الصحة العالمية", "A specialized agency of the United Nations responsible for international public health."),
        // Political / Organizations / Economics
        ("UN", "United Nations", "politics", "الأمم المتحدة", "An intergovernmental organization promoting international cooperation and peace."),
        ("NATO", "North Atlantic Treaty Organization", "politics", "حلف شمال الأطلسي (الناتو)", "An intergovernmental military alliance between European and North American countries."),
        ("EU", "European Union", "politics", "الاتحاد الأوروبي", "A political and economic union of European member states."),
        ("GDP", "Gross Domestic Product", "politics", "الناتج المحلي الإجمالي", "The total monetary value of all finished goods and services produced within a country."),
        ("IMF", "International Monetary Fund", "politics", "صندوق النقد الدولي", "An international financial institution promoting global monetary cooperation."),
        ("NGO", "Non-Governmental Organization", "politics", "منظمة غير حكومية", "An organization operating independently of any government."),
        // General / Daily
        ("ASAP", "As Soon As Possible", "general", "في أقرب وقت ممكن", "Used to emphasize urgency in completing a task."),
        ("BTW", "By The Way", "general", "بالمناسبة", "Used to introduce a new or incidental remark."),
        ("FYI", "For Your Information", "general", "للعلم، لإحاطتك علماً", "Used when sharing information that requires no immediate action."),
        ("TBD", "To Be Determined", "general", "سيُحدَّد لاحقاً", "Used when a detail, date, or decision has not yet been finalized."),
        ("ETA", "Estimated Time of Arrival", "general", "الوقت المتوقع للوصول", "The expected time when a person, vehicle, or delivery will arrive."),
        ("FAQ", "Frequently Asked Questions", "general", "الأسئلة الشائعة", "A list of common questions and answers about a topic or service."),
        ("DIY", "Do It Yourself", "general", "اصنعها بنفسك", "Building, modifying, or repairing things without direct professional help."),
        // Multi-meaning acronyms
        ("AI", "Artificial Intelligence", "tech", "الذكاء الاصطناعي", "Simulation of human intelligence processes by computer systems."),
        ("AI", "Artificial Insemination", "medical", "التلقيح الاصطناعي", "A medical/veterinary fertility procedure."),
        ("AI", "Adobe Illustrator", "tech", "أدوبي إليستريتور", "Vector graphics editing software file format (.ai)."),
        ("OS", "Operating System", "tech", "نظام التشغيل", "System software managing computer hardware and software resources."),
        ("OS", "Oculus Sinister (Left Eye)", "medical", "العين اليسرى (مصطلح طبي)", "Used in ophthalmology prescriptions to denote the left eye."),
        ("PR", "Pull Request", "tech", "طلب دمج (برمجة)", "A proposed change submitted for review in Git/version control workflows."),
        ("PR", "Public Relations", "business", "العلاقات العامة", "Managing the spread of information between an organization and the public."),
        ("PR", "Personal Record", "general", "رقم قياسي شخصي", "A person's best recorded performance in fitness or sports."),
    ];

    for (acr, full_form, domain, ar_meaning, desc) in acronyms {
        conn.execute(
            "INSERT INTO acronyms_fts (acronym, full_form, domain, ar_meaning, description)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![acr, full_form, domain, ar_meaning, desc],
        )
        .map_err(|e| format!("Failed seeding acronym: {e}"))?;
    }
    Ok(())
}
