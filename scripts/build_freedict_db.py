#!/usr/bin/env python3
"""
Compile FreeDict EN-AR and AR-EN TEI XML files into a compact, fast SQLite DB
(src-tauri/resources/hint_dict.db) for instant offline bidirectional lookup
and predictive typing suggestions inside Hint.

Source data license: GNU GPL v2.0+ (FreeDict / Arabeyes.org).
"""
from __future__ import annotations

import os
import re
import sqlite3
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

TASHKEEL_RE = re.compile(r"[\u0610-\u061A\u064B-\u065F\u0670\u06D6-\u06DC\u06DF-\u06E4\u06E7\u06E8\u06EA-\u06ED\u0640]")


def normalize_text(s: str) -> str:
    s = s.strip().lower()
    s = TASHKEEL_RE.sub("", s)
    s = (
        s.replace("أ", "ا")
        .replace("إ", "ا")
        .replace("آ", "ا")
        .replace("ٱ", "ا")
        .replace("ى", "ي")
        .replace("ة", "ه")
    )
    return re.sub(r"\s+", " ", s)


def parse_tei_entries(tei_path: Path, lang: str):
    """Stream-parse FreeDict TEI XML entries yielding (word, translations_joined)."""
    sep = "، " if lang == "en" else ", "
    seen_words: dict[str, list[str]] = {}
    seen_sets: dict[str, set[str]] = {}

    for _event, elem in ET.iterparse(str(tei_path), events=("end",)):
        local_tag = elem.tag.rsplit("}", 1)[-1]
        if local_tag != "entry":
            continue

        orth_text = ""
        quotes: list[str] = []
        for sub in elem.iter():
            stag = sub.tag.rsplit("}", 1)[-1]
            if stag == "orth" and not orth_text and sub.text:
                orth_text = sub.text.strip()
            elif stag == "quote" and sub.text:
                q = sub.text.strip()
                if q:
                    quotes.append(q)

        elem.clear()
        if not orth_text or not quotes:
            continue

        key = orth_text.lower()
        if key not in seen_words:
            seen_words[key] = []
            seen_sets[key] = set()
            # Keep original casing of first occurrence via tuple list below
            seen_words[key].append(orth_text)  # index 0 = display headword

        qset = seen_sets[key]
        bucket = seen_words[key]
        for q in quotes:
            ql = q.lower()
            if ql not in qset:
                qset.add(ql)
                bucket.append(q)

    for key, items in seen_words.items():
        word = items[0]
        trans_list = items[1:]
        if not trans_list:
            continue
        # Cap huge duplicate synonym walls at 16 distinct glosses for readability
        yield word, key, normalize_text(word), sep.join(trans_list[:16]), lang


def build_db(eng_ara_tei: Path, ara_eng_tei: Path, out_db: Path) -> None:
    out_db.parent.mkdir(parents=True, exist_ok=True)
    tmp_db = out_db.with_suffix(".db.tmp")
    if tmp_db.exists():
        tmp_db.unlink()

    conn = sqlite3.connect(str(tmp_db))
    cur = conn.cursor()
    cur.executescript(
        """
        PRAGMA journal_mode = OFF;
        PRAGMA synchronous = OFF;
        PRAGMA temp_store = MEMORY;
        PRAGMA page_size = 4096;

        CREATE TABLE meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE dict_entries (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            word TEXT NOT NULL,
            word_lower TEXT NOT NULL,
            word_norm TEXT NOT NULL,
            translations TEXT NOT NULL,
            lang TEXT NOT NULL
        );
        """
    )

    rows = []
    count_en = 0
    for row in parse_tei_entries(eng_ara_tei, "en"):
        rows.append(row)
        count_en += 1
        if len(rows) >= 10000:
            cur.executemany(
                "INSERT INTO dict_entries (word, word_lower, word_norm, translations, lang) VALUES (?, ?, ?, ?, ?)",
                rows,
            )
            rows.clear()
    if rows:
        cur.executemany(
            "INSERT INTO dict_entries (word, word_lower, word_norm, translations, lang) VALUES (?, ?, ?, ?, ?)",
            rows,
        )
        rows.clear()

    count_ar = 0
    for row in parse_tei_entries(ara_eng_tei, "ar"):
        rows.append(row)
        count_ar += 1
        if len(rows) >= 10000:
            cur.executemany(
                "INSERT INTO dict_entries (word, word_lower, word_norm, translations, lang) VALUES (?, ?, ?, ?, ?)",
                rows,
            )
            rows.clear()
    if rows:
        cur.executemany(
            "INSERT INTO dict_entries (word, word_lower, word_norm, translations, lang) VALUES (?, ?, ?, ?, ?)",
            rows,
        )
        rows.clear()

    # Build indexes + compact external-content FTS5 table for ultra-fast reverse search
    cur.executescript(
        """
        CREATE INDEX idx_dict_lang_lower ON dict_entries(lang, word_lower);
        CREATE INDEX idx_dict_norm ON dict_entries(word_norm);

        CREATE VIRTUAL TABLE dict_fts USING fts5(
            word,
            translations,
            content='dict_entries',
            content_rowid='id',
            tokenize='unicode61'
        );
        INSERT INTO dict_fts(dict_fts) VALUES('rebuild');
        """
    )
    cur.executemany(
        "INSERT INTO meta (key, value) VALUES (?, ?)",
        [
            ("source", "FreeDict / Arabeyes.org (eng-ara 0.6.3 + ara-eng 0.6.3)"),
            ("license", "GPL-2.0-or-later"),
            ("count_en", str(count_en)),
            ("count_ar", str(count_ar)),
            ("total", str(count_en + count_ar)),
        ],
    )
    conn.commit()
    cur.execute("VACUUM")
    conn.close()

    if out_db.exists():
        out_db.unlink()
    os.replace(tmp_db, out_db)

    size_mb = out_db.stat().st_size / (1024 * 1024)
    print(f"Built {out_db} ({size_mb:.2f} MB) — EN->AR: {count_en}, AR->EN: {count_ar}, Total: {count_en + count_ar}")


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    if len(sys.argv) < 3:
        print("Usage: build_freedict_db.py <eng-ara.tei> <ara-eng.tei> [out.db]")
        return 1
    eng_ara = Path(sys.argv[1])
    ara_eng = Path(sys.argv[2])
    out_db = (
        Path(sys.argv[3])
        if len(sys.argv) >= 4
        else Path(__file__).resolve().parent.parent / "src-tauri" / "resources" / "hint_dict.db"
    )
    build_db(eng_ara, ara_eng, out_db)

    # Self-test critical lookups
    conn = sqlite3.connect(str(out_db))
    for q in ["pay", "play", "run", "idle", "book", "بداية", "سلام", "مرحبا", "شمس", "حاسوب"]:
        nq = normalize_text(q)
        exact = conn.execute(
            "SELECT word, lang, translations FROM dict_entries WHERE word_lower = ? OR word_norm = ? LIMIT 3",
            (q.lower(), nq),
        ).fetchall()
        print(f"  [{q}] -> {exact}")
    conn.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
