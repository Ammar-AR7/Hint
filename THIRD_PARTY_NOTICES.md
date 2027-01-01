# Third-Party Notices — Hint

Hint's application source code is released under the **MIT License** (see `LICENSE`).

## Offline Bilingual Dictionary Database (`resources/hint_dict.db`)

The standalone SQLite dictionary database (`src-tauri/resources/hint_dict.db`) is compiled and enriched cleanly offline using `scripts/build_freedict_db.py` and `scripts/enrich_dict_db.py` from the following open lexical resources:

### 1. Bilingual EN↔AR Translations — FreeDict / Arabeyes.org
- **Source:** [FreeDict](https://freedict.org/) — *English-Arabic* (`eng-ara` v0.6.3, 87,424 headwords) and *Arabic-English* (`ara-eng` v0.6.3, 52,632 headwords; 140,056 total entries), originally compiled by [Arabeyes.org](https://www.arabeyes.org/).
- **License:** GNU General Public License v2.0 or later (**GPL-2.0-or-later**).
- **Distribution:** Packaged separately as a standalone SQLite data file (`resources/hint_dict.db`) generated from official FreeDict TEI XML sources via `scripts/build_freedict_db.py`.
- **Corresponding Data Source:** `eng-ara-0.6.3.src.tar.xz` and `ara-eng-0.6.3.src.tar.xz` from `https://download.freedict.org/dictionaries/`.

### 2. IPA Phonetics — CMU Pronouncing Dictionary (`cmudict`)
- **Source:** [Carnegie Mellon University Pronouncing Dictionary](https://github.com/cmusphinx/cmudict) (`cmudict.dict`, converted from ARPAbet to IPA by `scripts/enrich_dict_db.py`).
- **Copyright:** Copyright (C) 1993–2015 Carnegie Mellon University. All rights reserved.
- **License:** **BSD-2-Clause** (permissive redistribution notice: source/binary redistribution permitted with copyright notice, conditions, and disclaimer preserved; no endorsement implied).
- **Corresponding Data Source:** `https://raw.githubusercontent.com/cmusphinx/cmudict/master/cmudict.dict`.

### 3. POS Tags, Irregular Inflections, English Definitions, Examples & Compound Expressions — Open English WordNet 2026
- **Source:** [Open English WordNet 2026](https://github.com/globalwordnet/english-wordnet) (`english-wordnet-2026-json.zip`, 128,063 entries, 107,535 synsets), derived from **Princeton WordNet 3.1**.
- **Copyright:** Open English WordNet 2026 Copyright 2026 by the Open English WordNet Team; WordNet 3.1 Copyright 2011 by Princeton University. All rights reserved.
- **License:** Creative Commons Attribution 4.0 International (**CC BY 4.0**) and the **Princeton WordNet License** (`WNDB_License.txt`).
- **Attribution & Modifications:** Entries are filtered to concise primary definitions (up to 3 senses per part of speech, plus multi-word compound expressions/phrasal verbs up to 4 tokens) and combined with deterministic regular English morphological inflection helpers in `scripts/enrich_dict_db.py`.
- **Corresponding Data Source:** `https://github.com/globalwordnet/english-wordnet/releases/download/2026-edition/english-wordnet-2026-json.zip`.

### 4. Closed-Class English Function Words
- **Source:** Hand-authored compact table inside `scripts/enrich_dict_db.py` covering high-frequency English conjunctions, prepositions, determiners, pronouns, auxiliaries, and interjections omitted by WordNet (e.g., `and`, `the`, `in`, `hello`).
- **License:** **MIT License** (Hint project).

### 5. Spoken Word Frequency Lists (`word_freq` & `word_bigrams`)
- **Source:** [hermitdave/FrequencyWords](https://github.com/hermitdave/FrequencyWords) (`2018/ar/ar_50k.txt` and `2018/en/en_50k.txt`, derived from OpenSubtitles), compiled by `scripts/build_freq_table.py` together with curated conversational Arabic/dialect boost lists.
- **License:** **MIT License** (FrequencyWords repository scripts and packaging) / OpenSubtitles derived frequency counts.

## Optional Offline Arabic TTS Runtime (Not Committed to Git)

Hint supports local offline Arabic speech synthesis via [Piper TTS](https://github.com/rhasspy/piper) (**MIT License**) and the `ar_JO-kareem-medium` voice model from [rhasspy/piper-voices](https://huggingface.co/rhasspy/piper-voices). Binaries and ONNX voice models are excluded from Git and only bundled locally when present.

## Optional Local Language Models

Hint does not commit model weights to Git. Users may load compatible open-weight models locally (such as Mozilla Firefox Translations / Bergamot, Helsinki-NLP OPUS-MT, Meta NLLB-200, or Tencent HY-MT1.5-1.8B GGUF) under their respective upstream licenses.
