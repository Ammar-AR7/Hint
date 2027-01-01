# Third-Party Notices — Hint

Hint's application source code is released under the **MIT License** (see `LICENSE`).

## Offline Bilingual Dictionary Database (`resources/hint_dict.db`)

- **Source:** [FreeDict](https://freedict.org/) — *English-Arabic* (`eng-ara` v0.6.3, 87,424 headwords) and *Arabic-English* (`ara-eng` v0.6.3, 52,996 headwords), originally compiled by [Arabeyes.org](https://www.arabeyes.org/).
- **License:** GNU General Public License v2.0 or later (**GPL-2.0-or-later**).
- **Distribution:** Packaged separately as a standalone SQLite data file (`resources/hint_dict.db`) and generated cleanly from the official FreeDict TEI XML sources using `scripts/build_freedict_db.py`.
- **Corresponding Data Source:** Official FreeDict releases (`eng-ara-0.6.3.src.tar.xz` and `ara-eng-0.6.3.src.tar.xz`) from `https://download.freedict.org/dictionaries/`.

## Optional Local Language Models

Hint does not commit model weights to Git. Users may load compatible open-weight models locally (such as Mozilla Firefox Translations / Bergamot, Helsinki-NLP OPUS-MT, Meta NLLB-200, or Tencent HY-MT1.5-1.8B GGUF) under their respective upstream licenses.
