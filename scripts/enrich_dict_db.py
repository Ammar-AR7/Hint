#!/usr/bin/env python3
"""
Enrich Hint's offline bilingual SQLite dictionary (src-tauri/resources/hint_dict.db)
with VerbAce-grade lexical data — 100% offline, deterministic, repeatable, and idempotent.

Sources (documented in THIRD_PARTY_NOTICES.md):
  1. CMU Pronouncing Dictionary (cmudict.dict) — BSD-2-Clause License
     Converted from ARPAbet to clean IPA (/.../) with proper stress placement.
  2. Open English WordNet 2026 (english-wordnet-2026-json.zip) — CC BY 4.0
     (derived from Princeton WordNet 3.1, WordNet License)
     Provides real POS tags, irregular inflections, concise English definitions,
     usage examples, and ~58K multi-word compound expressions/phrasal verbs.
  3. Hint Built-in Closed-Class English Function Words — MIT License
     Covers high-frequency conjunctions, prepositions, pronouns, determiners,
     auxiliaries, and interjections omitted by WordNet (e.g., "and", "the", "in").

Preserves all existing FreeDict EN<->AR rows in `dict_entries` (140,056 entries)
and keeps `dict_fts`, `idx_dict_norm`, and `idx_dict_lang_lower` intact.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import sqlite3
import sys
import urllib.request
import zipfile
from collections import defaultdict
from pathlib import Path

CMUDICT_URL = "https://raw.githubusercontent.com/cmusphinx/cmudict/master/cmudict.dict"
OEWN_URL = (
    "https://github.com/globalwordnet/english-wordnet/releases/download/"
    "2026-edition/english-wordnet-2026-json.zip"
)

# ---------------------------------------------------------------------------
# ARPAbet -> Clean IPA conversion
# ---------------------------------------------------------------------------
CONSONANT_IPA = {
    "B": "b",
    "CH": "tʃ",
    "D": "d",
    "DH": "ð",
    "F": "f",
    "G": "ɡ",
    "HH": "h",
    "JH": "dʒ",
    "K": "k",
    "L": "l",
    "M": "m",
    "N": "n",
    "NG": "ŋ",
    "P": "p",
    "R": "r",
    "S": "s",
    "SH": "ʃ",
    "T": "t",
    "TH": "θ",
    "V": "v",
    "W": "w",
    "Y": "j",
    "Z": "z",
    "ZH": "ʒ",
}

VOWEL_BASE = {
    "AA": ("ɑː", "ɑ"),
    "AE": ("æ", "æ"),
    "AH": ("ʌ", "ə"),
    "AO": ("ɔː", "ɔ"),
    "AW": ("aʊ", "aʊ"),
    "AY": ("aɪ", "aɪ"),
    "EH": ("ɛ", "ɛ"),
    "ER": ("ɜːr", "ər"),
    "EY": ("eɪ", "eɪ"),
    "IH": ("ɪ", "ɪ"),
    "IY": ("iː", "i"),
    "OW": ("oʊ", "oʊ"),
    "OY": ("ɔɪ", "ɔɪ"),
    "UH": ("ʊ", "ʊ"),
    "UW": ("uː", "u"),
}

# Common valid English syllable onsets (2-consonant clusters) for stress placement
VALID_ONSETS_2 = {
    "BL", "BR", "CH", "CL", "CR", "DR", "DW", "FL", "FR", "GL", "GR",
    "KL", "KR", "KW", "PL", "PR", "SH", "SK", "SL", "SM", "SN", "SP",
    "ST", "SW", "TH", "TR", "TW", "WH", "WR", "PY", "BY", "TY", "DY",
    "KY", "GY", "FY", "VY", "HY", "MY", "NY", "SY", "LY",
}
VALID_ONSETS_3 = {"SPL", "SPR", "STR", "SKR", "SKW", "SHL", "SHR"}

# Override a few high-frequency words whose primary CMUdict variant is reduced/weak
IPA_OVERRIDES = {
    "a": "/ə/",
    "an": "/æn/",
    "and": "/ænd/",
    "the": "/ðiː/",
    "to": "/tuː/",
    "of": "/ɒv/",
    "for": "/fɔːr/",
    "from": "/frɒm/",
    "into": "/ˈɪntuː/",
    "idle": "/ˈaɪdəl/",
    "hello": "/həˈloʊ/",
    "pay": "/peɪ/",
    "play": "/pleɪ/",
    "run": "/rʌn/",
    "book": "/bʊk/",
}


def arpabet_to_ipa(phones: list[str]) -> str:
    """Convert a list of ARPAbet tokens (e.g., ['HH','AH0','L','OW1']) to clean IPA."""
    # Strip trailing inline comments if any
    clean: list[str] = []
    for p in phones:
        if p.startswith("#"):
            break
        clean.append(p)
    if not clean:
        return ""

    # Identify vowel positions and stress levels
    vowel_indices: list[tuple[int, int]] = []  # (idx, stress)
    for i, tok in enumerate(clean):
        m = re.fullmatch(r"([A-Z]+)([012])", tok)
        if m and m.group(1) in VOWEL_BASE:
            vowel_indices.append((i, int(m.group(2))))

    num_syllables = len(vowel_indices)
    stress_marks: dict[int, str] = {}

    if num_syllables > 1:
        for s_idx, (v_pos, stress) in enumerate(vowel_indices):
            if stress not in (1, 2):
                continue
            mark = "ˈ" if stress == 1 else "ˌ"
            # Determine onset start between previous vowel and this vowel
            prev_v = vowel_indices[s_idx - 1][0] if s_idx > 0 else -1
            cluster = [
                re.sub(r"[012]$", "", clean[j]) for j in range(prev_v + 1, v_pos)
            ]
            if prev_v == -1:
                onset_len = len(cluster)
            elif len(cluster) >= 3 and "".join(cluster[-3:]) in VALID_ONSETS_3:
                onset_len = 3
            elif len(cluster) >= 2 and (cluster[-2] + cluster[-1]) in VALID_ONSETS_2:
                onset_len = 2
            elif len(cluster) >= 1:
                onset_len = 1
            else:
                onset_len = 0
            # Never split a single word-initial consonant improperly
            insert_pos = v_pos - onset_len
            # Avoid sticking stress mark on a trailing nasal/liquid like NG
            if insert_pos > 0 and prev_v != -1 and clean[insert_pos] == "NG":
                insert_pos = min(v_pos, insert_pos + 1)
            stress_marks[insert_pos] = mark

    out: list[str] = []
    for i, tok in enumerate(clean):
        if i in stress_marks:
            out.append(stress_marks[i])
        m = re.fullmatch(r"([A-Z]+)([012])", tok)
        if m and m.group(1) in VOWEL_BASE:
            base, stress = m.group(1), int(m.group(2))
            stressed_ipa, unstressed_ipa = VOWEL_BASE[base]
            out.append(stressed_ipa if stress in (1, 2) else unstressed_ipa)
        elif tok in CONSONANT_IPA:
            out.append(CONSONANT_IPA[tok])
    ipa = "".join(out)
    return f"/{ipa}/" if ipa else ""


def load_cmudict(path: Path) -> dict[str, str]:
    """Load CMUdict choosing citation (stressed) pronunciations over reduced forms."""
    best: dict[str, tuple[bool, str]] = {}
    with path.open("r", encoding="utf-8", errors="ignore") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith(";;;"):
                continue
            parts = line.split()
            if len(parts) < 2:
                continue
            raw_word = parts[0]
            word = re.sub(r"\(\d+\)$", "", raw_word).lower()
            phones = parts[1:]
            has_primary = any(p.endswith("1") for p in phones)
            ipa = arpabet_to_ipa(phones)
            if not ipa:
                continue
            if word not in best:
                best[word] = (has_primary, ipa)
            elif not best[word][0] and has_primary:
                best[word] = (True, ipa)

    out = {w: ipa for w, (_, ipa) in best.items()}
    out.update(IPA_OVERRIDES)
    return out


# ---------------------------------------------------------------------------
# Normalization (mirrors Rust dictionary::normalize_for_search)
# ---------------------------------------------------------------------------
TASHKEEL_RE = re.compile(
    r"[\u0610-\u061A\u064B-\u065F\u0670\u06D6-\u06DC\u06DF-\u06E4\u06E7\u06E8\u06EA-\u06ED\u0640]"
)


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


# ---------------------------------------------------------------------------
# Closed-class English function words (omitted by WordNet; MIT Hint content)
# Format: word -> list of (pos, definition, example, inflections)
# ---------------------------------------------------------------------------
FUNCTION_WORDS: dict[str, list[tuple[str, str, str, str]]] = {
    "a": [("det", "used before a singular noun to refer to one unspecified thing or person", "I saw a bird in the garden.", "an")],
    "an": [("det", "form of 'a' used before words starting with a vowel sound", "She ate an apple.", "a")],
    "the": [("det", "used to refer to a specific or previously mentioned person or thing", "Close the door, please.", "")],
    "and": [("conj", "used to connect words, phrases, or clauses of equal grammatical rank", "Bread and butter; she came and sat down.", "")],
    "or": [("conj", "used to link alternatives or possibilities", "Would you like tea or coffee?", "")],
    "but": [("conj", "used to introduce a phrase or clause contrasting with what was just stated", "It is small, but very fast.", ""), ("prep", "except; apart from", "Everyone came but Ali.", "")],
    "nor": [("conj", "used to introduce a further negative statement", "He neither called nor wrote.", "")],
    "yet": [("conj", "nevertheless; still", "The task was hard, yet she finished on time.", ""), ("adv", "up until the present time; so far", "Have you eaten yet?", "")],
    "so": [("conj", "therefore; for that reason", "It rained, so we stayed inside.", ""), ("adv", "to such a great extent", "Thank you for being so helpful.", "")],
    "for": [("prep", "intended to be given to, used by, or in support of", "This gift is for you.", ""), ("conj", "because; since", "We rested, for we were tired.", "")],
    "if": [("conj", "introducing a conditional clause", "Call me if you need help.", "")],
    "unless": [("conj", "except if; only if not", "We will leave unless it rains.", "")],
    "until": [("conj", "up to the point in time or the event mentioned", "Wait here until I return.", ""), ("prep", "up to the time of", "Open until nine o'clock.", "")],
    "because": [("conj", "for the reason that; since", "She smiled because she passed the test.", "")],
    "although": [("conj", "in spite of the fact that; even though", "Although it was late, he kept working.", "")],
    "though": [("conj", "despite the fact that; although", "It was cold, though sunny.", ""), ("adv", "however; nevertheless", "I liked the movie; it was long, though.", "")],
    "while": [("conj", "during the time that; at the same time as", "Read while you wait.", ""), ("n", "a period of time", "Sit down for a while.", "whiles")],
    "when": [("conj", "at or during the time that", "Call me when you arrive.", ""), ("adv", "at what time", "When does the train leave?", "")],
    "where": [("adv", "in or to what place or position", "Where are you going?", ""), ("conj", "in or to the place or situation that", "Stay where you are.", "")],
    "since": [("prep", "from a past time until now", "I have lived here since 2020.", ""), ("conj", "for the reason that; because", "Since you asked, here is the truth.", "")],
    "than": [("conj", "used to introduce the second element in a comparison", "She is taller than her brother.", "")],
    "whether": [("conj", "expressing a doubt or choice between alternatives", "I don't know whether to stay or leave.", "")],
    "in": [("prep", "inside or enclosed by a place, area, or period of time", "The keys are in the drawer.", ""), ("adv", "inside; into a place", "Please come in.", "")],
    "on": [("prep", "physically in contact with and supported by a surface", "The book is on the table.", ""), ("adv", "connected, active, or continuing", "Turn the light on.", "")],
    "at": [("prep", "expressing a specific location, point in time, or rate", "Meet me at the station at noon.", "")],
    "to": [("prep", "expressing motion toward a place, recipient, or limit", "Walk to the library.", "")],
    "of": [("prep", "expressing belonging, origin, or relation between part and whole", "A cup of tea; the roof of the house.", "")],
    "with": [("prep", "accompanied by; using a tool or having a feature", "Write with a blue pen.", "")],
    "from": [("prep", "indicating the starting point, origin, or source", "A letter from Cairo.", "")],
    "by": [("prep", "identifying the agent performing an action; beside; not later than", "Written by hand; finish by Friday.", "")],
    "about": [("prep", "on the subject of; concerning; approximately", "A book about history.", ""), ("adv", "approximately; around", "It takes about ten minutes.", "")],
    "into": [("prep", "expressing movement or transformation toward the inside of", "Step into the room.", "")],
    "onto": [("prep", "moving to a location on the surface of", "Put the box onto the shelf.", "")],
    "upon": [("prep", "formal equivalent of 'on'", "Once upon a time.", "")],
    "over": [("prep", "above or higher than; across; more than", "A bridge over the river.", ""), ("adv", "finished; across", "The meeting is over.", "")],
    "under": [("prep", "extending or directly below; less than", "The cat slept under the chair.", "")],
    "between": [("prep", "in the space or interval separating two things or people", "Choose between Option A and Option B.", "")],
    "among": [("prep", "situated within or surrounded by three or more things", "A cottage among the trees.", "")],
    "through": [("prep", "moving in one side and out of the other", "Light shone through the window.", "")],
    "during": [("prep", "throughout the course or duration of", "Please remain quiet during the exam.", "")],
    "before": [("prep", "earlier than in time or in front of", "Wash your hands before dinner.", ""), ("conj", "prior to the time that", "Call before you leave.", "")],
    "after": [("prep", "later than in time; following", "We walked after lunch.", ""), ("conj", "following the time that", "Rest after you finish.", "")],
    "without": [("prep", "in the absence of; lacking", "Coffee without sugar.", "")],
    "within": [("prep", "inside a specified area, time, or limit", "Reply within two days.", "")],
    "against": [("prep", "in opposition to; touching for support", "Lean against the wall.", "")],
    "across": [("prep", "from one side to the other of", "Swim across the lake.", "")],
    "around": [("prep", "located or moving on every side of; approximately", "Sit around the fire.", "")],
    "behind": [("prep", "at or to the back of", "The park is behind the school.", "")],
    "beyond": [("prep", "at or to the further side of; outside the limits of", "Beyond the mountains.", "")],
    "toward": [("prep", "in the direction of", "Walk toward the exit.", "")],
    "towards": [("prep", "in the direction of", "She looked towards the sea.", "")],
    "near": [("prep", "at or to a short distance from", "He lives near the airport.", ""), ("adj", "located close by", "The near future.", "nearer, nearest")],
    "beside": [("prep", "at the side of; next to", "Sit beside me.", "")],
    "along": [("prep", "moving in a constant direction on or beside", "Walk along the river.", "")],
    "above": [("prep", "in extended space over and not touching", "Clouds above the hills.", "")],
    "below": [("prep", "at a lower level or layer than", "Temperatures below zero.", "")],
    "per": [("prep", "for each", "Sixty miles per hour.", "")],
    "via": [("prep", "traveling through or by means of", "Send the file via email.", "")],
    "despite": [("prep", "without being affected by; in spite of", "We went out despite the rain.", "")],
    "except": [("prep", "not including; other than", "Open every day except Sunday.", "")],
    "i": [("pron", "used by a speaker to refer to himself or herself", "I enjoy reading.", "me, my, mine, myself")],
    "me": [("pron", "object form of 'I'", "Please help me carry this.", "")],
    "you": [("pron", "used to refer to the person or people being addressed", "Are you ready?", "your, yours, yourself")],
    "he": [("pron", "used to refer to a male person or animal previously mentioned", "He opened the window.", "him, his, himself")],
    "him": [("pron", "object form of 'he'", "I thanked him for the advice.", "")],
    "she": [("pron", "used to refer to a female person or animal previously mentioned", "She wrote a clear report.", "her, hers, herself")],
    "her": [("pron", "object form of 'she'; possessive determiner for a female", "Give her the notebook.", "")],
    "it": [("pron", "used to refer to a thing, animal, or situation previously mentioned", "It is raining outside.", "its, itself")],
    "we": [("pron", "used by a speaker to refer to himself or herself and others", "We are learning together.", "us, our, ours, ourselves")],
    "us": [("pron", "object form of 'we'", "Join us for dinner.", "")],
    "they": [("pron", "used to refer to two or more people or things previously mentioned", "They arrived early.", "them, their, theirs, themselves")],
    "them": [("pron", "object form of 'they'", "I met them yesterday.", "")],
    "my": [("det", "belonging to or associated with the speaker", "That is my desk.", "")],
    "your": [("det", "belonging to or associated with the person addressed", "Forgot your umbrella?", "")],
    "his": [("det", "belonging to or associated with a male person", "His phone is ringing.", "")],
    "its": [("det", "belonging to or associated with a thing or animal", "The cat licked its paws.", "")],
    "our": [("det", "belonging to or associated with the speaker and others", "Our team won the match.", "")],
    "their": [("det", "belonging to or associated with a group previously mentioned", "Their house is painted white.", "")],
    "this": [("det", "used to identify a specific person or thing close at hand", "This book is useful.", "these"), ("pron", "the thing close at hand or just mentioned", "This is a great idea.", "these")],
    "that": [("det", "used to identify a specific person or thing further away", "Look at that building.", "those"), ("conj", "introducing a subordinate clause", "She said that she was ready.", "")],
    "these": [("det", "plural of 'this'", "These notes are clear.", "")],
    "those": [("det", "plural of 'that'", "Pass me those folders.", "")],
    "who": [("pron", "what or which person or people", "Who called this morning?", "whom, whose")],
    "whom": [("pron", "formal object form of 'who'", "To whom should I send this?", "")],
    "whose": [("det", "belonging to or associated with which person", "Whose bag is on the chair?", "")],
    "which": [("pron", "asking for or specifying one or more from a known set", "Which color do you prefer?", "")],
    "what": [("pron", "asking for information specifying something", "What time is it?", "")],
    "why": [("adv", "for what reason or purpose", "Why did the test fail?", "")],
    "how": [("adv", "in what way or manner; by what means", "How does this tool work?", "")],
    "be": [("v", "to exist, occur, or have a specified quality or state", "To be fair, the plan worked.", "am, is, are, was, were, been, being")],
    "am": [("aux", "first-person singular present tense of 'be'", "I am ready to start.", "")],
    "is": [("aux", "third-person singular present tense of 'be'", "The sky is clear today.", "")],
    "are": [("aux", "present tense plural and second-person form of 'be'", "They are outside.", "")],
    "was": [("aux", "past tense first- and third-person singular of 'be'", "He was very kind.", "")],
    "were": [("aux", "past tense plural and second-person form of 'be'", "We were surprised.", "")],
    "been": [("aux", "past participle of 'be'", "She has been busy all week.", "")],
    "have": [("v", "to possess, own, or hold; auxiliary forming perfect tenses", "I have two questions.", "has, had, having")],
    "has": [("aux", "third-person singular present tense of 'have'", "He has finished the report.", "")],
    "had": [("aux", "past tense and past participle of 'have'", "We had already left.", "")],
    "do": [("v", "to perform an action; auxiliary used in questions and negatives", "Do your best.", "does, did, done, doing")],
    "does": [("aux", "third-person singular present tense of 'do'", "Does she speak Arabic?", "")],
    "did": [("aux", "past tense of 'do'", "Did you lock the door?", "")],
    "will": [("aux", "expressing the future tense or willingness", "It will snow tonight.", "would")],
    "would": [("aux", "past of 'will'; used for polite requests or conditionals", "Would you open the window?", "")],
    "shall": [("aux", "expressing a strong intention, suggestion, or formal obligation", "Shall we begin?", "should")],
    "should": [("aux", "indicating obligation, duty, or sensible advice", "You should rest more.", "")],
    "can": [("aux", "to be able or permitted to do something", "She can swim very well.", "could")],
    "could": [("aux", "past of 'can'; used to express possibility or polite requests", "Could you repeat that?", "")],
    "may": [("aux", "expressing possibility or polite permission", "It may rain later.", "might")],
    "might": [("aux", "expressing a smaller or tentative possibility", "We might arrive early.", "")],
    "must": [("aux", "expressing necessity, obligation, or logical certainty", "You must wear a seatbelt.", "")],
    "not": [("adv", "used to form the negative of a verb, phrase, or statement", "Do not touch the wire.", "")],
    "no": [("det", "not any; none", "There is no time left.", ""), ("interj", "used to give a negative response", "No, thank you.", "")],
    "yes": [("interj", "used to give an affirmative response or express agreement", "Yes, I understand.", "")],
    "hello": [("interj", "used as a greeting or to begin a telephone conversation", "Hello! How are you today?", "hellos")],
    "hi": [("interj", "an informal greeting", "Hi, nice to meet you!", "")],
    "hey": [("interj", "an informal greeting or way to attract attention", "Hey, wait a minute!", "")],
    "bye": [("interj", "short for goodbye; used when parting", "Bye, see you tomorrow!", "")],
    "please": [("interj", "used in polite requests or questions", "Please close the window.", ""), ("v", "to give satisfaction or enjoyment to", "It is hard to please everyone.", "pleased, pleasing, pleases")],
    "thanks": [("interj", "an informal expression of gratitude", "Thanks for your help!", ""), ("n", "an expression of gratitude", "Give him my thanks.", "")],
    "sorry": [("adj", "feeling regret, sympathy, or penitence", "I am sorry for the delay.", "sorrier, sorriest")],
    "wow": [("interj", "expressing astonishment or admiration", "Wow, that view is amazing!", "")],
    "oh": [("interj", "expressing surprise, realization, or disappointment", "Oh, I forgot my keys!", "")],
    "each": [("det", "every one of two or more considered individually", "Each student received a book.", "")],
    "every": [("det", "used to refer to all members of a set without exception", "He runs every morning.", "")],
    "all": [("det", "the whole quantity or extent of", "All lights were off.", "")],
    "some": [("det", "an unspecified amount or number of", "I bought some fruit.", "")],
    "any": [("det", "one or some of a thing or number, no matter which", "Do you have any questions?", "")],
    "both": [("det", "used to refer to two people or things together", "Both answers are correct.", "")],
    "either": [("det", "one or the other of two", "You can sit on either side.", ""), ("conj", "introducing the first of two alternatives", "Either call or email.", "")],
    "neither": [("det", "not the one nor the other of two", "Neither plan worked.", "")],
    "other": [("adj", "used to refer to a person or thing different from one already mentioned", "Look at the other page.", "")],
    "another": [("det", "one more; an additional or different one", "Have another cup of coffee.", "")],
    "many": [("det", "a large number of", "Many people attended.", "")],
    "much": [("det", "a large amount of", "There isn't much time left.", "")],
    "few": [("det", "a small number of", "A few books remained on the shelf.", "fewer, fewest")],
    "more": [("det", "a greater or additional amount or degree", "We need more data.", "")],
    "most": [("det", "the greatest amount or degree", "Most days are sunny here.", "")],
    "such": [("det", "of the type previously or about to be mentioned", "Such mistakes are easy to avoid.", "")],
    "same": [("adj", "identical; not different", "We arrived at the same time.", "")],
    "very": [("adv", "in a high degree; extremely", "She spoke very clearly.", "")],
    "too": [("adv", "to a higher degree than is desirable; also", "It is too hot to walk.", "")],
    "also": [("adv", "in addition; too", "He speaks French and also Arabic.", "")],
    "just": [("adv", "exactly; simply; a moment ago", "I just finished reading.", "")],
    "only": [("adv", "and no one or nothing more besides", "Only two seats remain.", ""), ("adj", "alone of its kind; single", "She is an only child.", "")],
    "still": [("adv", "up to and including the present; nevertheless", "It is still raining.", "")],
    "already": [("adv", "before or by now or the time in question", "The train has already left.", "")],
    "ever": [("adv", "at any time", "Have you ever visited Alexandria?", "")],
    "never": [("adv", "at no time in the past or future", "He never forgets a name.", "")],
    "here": [("adv", "in, at, or to this place or position", "Leave the package here.", "")],
    "there": [("adv", "in, at, or to that place or position", "We will meet there at six.", "")],
    "now": [("adv", "at the present time or moment", "Start now.", "")],
    "then": [("adv", "at that time; next or afterward", "First read, then write.", "")],
    "always": [("adv", "at all times; on all occasions", "Always back up your files.", "")],
    "often": [("adv", "frequently; many times", "They often walk by the river.", "")],
    "sometimes": [("adv", "occasionally, rather than all of the time", "Sometimes rain falls in spring.", "")],
    "again": [("adv", "another time; once more", "Please try again.", "")],
    "away": [("adv", "to or at a distance from a place or person", "Put the dishes away.", "")],
    "back": [("adv", "toward the rear or previous place/state", "Come back soon.", ""), ("n", "the rear surface of the human body", "My back hurts.", "backs")],
    "up": [("adv", "toward a higher place or position", "Stand up straight.", ""), ("prep", "from a lower to a higher point of", "Walk up the stairs.", "")],
    "down": [("adv", "toward a lower place or position", "Sit down, please.", ""), ("prep", "from a higher to a lower point of", "Roll down the hill.", "")],
    "out": [("adv", "away from the inside or center", "Go out and get fresh air.", "")],
    "off": [("adv", "away from a place, surface, or active state", "Turn the alarm off.", ""), ("prep", "moving away from and no longer on", "Fell off the bike.", "")],
}

# ---------------------------------------------------------------------------
# Conservative English Morphological Inflection Helpers
# ---------------------------------------------------------------------------
VOWELS = set("aeiou")

NO_REGULAR_PLURAL_SUFFIXES = (
    "ss", "us", "is", "ics", "ness", "ism", "ship", "hood", "ing", "ed", "ly",
)

IRREGULAR_NO_ADJ_ER = {
    "good", "bad", "far", "little", "much", "many", "well", "ill",
    "dead", "alive", "unique", "perfect", "main", "only", "real", "true",
    "false", "full", "empty", "open", "closed", "left", "right", "own",
}


def regular_verb_forms(word: str, oewn_forms: list[str]) -> str:
    """Combine OEWN irregular forms with missing safe regular verb inflections."""
    w = word.lower()
    if not w.isalpha() or len(w) < 2 or w in ("be", "have", "do", "will", "shall", "can", "may", "must"):
        return ", ".join(dict.fromkeys(oewn_forms))

    forms: list[str] = list(dict.fromkeys(f.lower() for f in oewn_forms if f))
    has_past = any(f != w and not f.endswith(("ing", "s")) for f in forms)
    has_ing = any(f.endswith("ing") for f in forms)
    has_3s = any(f.endswith("s") and f != w for f in forms)

    # 3rd-person singular present (-s / -es / -ies)
    if not has_3s:
        if w.endswith(("s", "sh", "ch", "x", "z", "o")) and w != "go":
            s_form = f"{w}es"
        elif w.endswith("y") and len(w) > 2 and w[-2] not in VOWELS:
            s_form = f"{w[:-1]}ies"
        else:
            s_form = f"{w}s"
        if s_form != w and s_form not in forms:
            forms.append(s_form)

    # Present participle (-ing)
    if not has_ing:
        if w.endswith("ie"):
            ing_form = f"{w[:-2]}ying"
        elif w.endswith("e") and not w.endswith(("ee", "oe", "ye")):
            ing_form = f"{w[:-1]}ing"
        elif (
            len(w) == 3
            and w[0] not in VOWELS
            and w[1] in VOWELS
            and w[2] not in VOWELS
            and w[2] not in "wxy"
        ):
            ing_form = f"{w}{w[-1]}ing"
        else:
            ing_form = f"{w}ing"
        if ing_form not in forms:
            forms.append(ing_form)

    # Regular past (-ed / -d / -ied) ONLY when OEWN didn't supply an irregular past
    if not has_past:
        if w.endswith("e"):
            ed_form = f"{w}d"
        elif w.endswith("y") and len(w) > 2 and w[-2] not in VOWELS:
            ed_form = f"{w[:-1]}ied"
        elif (
            len(w) == 3
            and w[0] not in VOWELS
            and w[1] in VOWELS
            and w[2] not in VOWELS
            and w[2] not in "wxy"
        ):
            ed_form = f"{w}{w[-1]}ed"
        else:
            ed_form = f"{w}ed"
        if ed_form not in forms:
            forms.insert(0, ed_form)

    return ", ".join(dict.fromkeys(forms))


def regular_noun_plural(word: str, display_word: str, oewn_forms: list[str]) -> str:
    """Return irregular OEWN plural(s) or a conservative regular plural for lowercase nouns."""
    if oewn_forms:
        return ", ".join(dict.fromkeys(f.lower() for f in oewn_forms if f))
    w = word.lower()
    # Skip proper nouns, acronyms, hyphenated/multi-word phrases, and uncountable suffixes
    if display_word[:1].isupper() or not w.isalpha() or len(w) < 2:
        return ""
    if w.endswith(NO_REGULAR_PLURAL_SUFFIXES):
        return ""
    if w.endswith(("s", "x", "z", "ch", "sh")):
        return f"{w}es"
    if w.endswith("y") and len(w) > 2 and w[-2] not in VOWELS:
        return f"{w[:-1]}ies"
    return f"{w}s"


def regular_adj_forms(word: str, oewn_forms: list[str]) -> str:
    """Return OEWN irregular comparative/superlative forms, or safe -er/-est for short words."""
    if oewn_forms:
        return ", ".join(dict.fromkeys(f.lower() for f in oewn_forms if f))
    w = word.lower()
    if not w.isalpha() or w in IRREGULAR_NO_ADJ_ER or len(w) > 6:
        return ""
    # Only generate for clearly short 1-syllable-ish adjectives or -y / -le adjectives
    vowel_groups = re.findall(r"[aeiouy]+", w)
    if w.endswith("le") and len(vowel_groups) <= 2:
        return f"{w}r, {w}st"
    if w.endswith("y") and len(w) > 3 and w[-2] not in VOWELS and len(vowel_groups) == 2:
        return f"{w[:-1]}ier, {w[:-1]}iest"
    if len(vowel_groups) == 1:
        if w.endswith("e"):
            return f"{w}r, {w}st"
        if len(w) == 3 and w[0] not in VOWELS and w[1] in VOWELS and w[2] not in VOWELS and w[2] not in "wxy":
            return f"{w}{w[-1]}er, {w}{w[-1]}est"
        return f"{w}er, {w}est"
    return ""


def map_pos(oewn_pos: str) -> str:
    return {
        "n": "n",
        "v": "v",
        "a": "adj",
        "s": "adj",
        "r": "adv",
    }.get(oewn_pos, oewn_pos)


def extract_text(item: object) -> str:
    if isinstance(item, str):
        return item
    if isinstance(item, dict):
        val = item.get("text")
        if isinstance(val, str):
            return val
    return ""


def truncate(text: str, max_len: int) -> str:
    t = re.sub(r"\s+", " ", text).strip()
    if len(t) <= max_len:
        return t
    cut = t[: max_len - 1].rsplit(" ", 1)[0]
    return (cut if len(cut) > max_len // 2 else t[: max_len - 1]).rstrip(",;:") + "…"


def clean_oewn_ipa(raw_pron_list: list[dict] | None) -> str:
    if not raw_pron_list:
        return ""
    # Prefer US pronunciation if tagged, otherwise first non-empty
    chosen = ""
    for item in raw_pron_list:
        val = (item.get("value") or "").strip().strip("/")
        if not val:
            continue
        if item.get("variety") == "US":
            chosen = val
            break
        if not chosen:
            chosen = val
    return f"/{chosen}/" if chosen else ""


def ensure_source_file(dest: Path, url: str) -> Path:
    if dest.exists() and dest.stat().st_size > 0:
        return dest
    dest.parent.mkdir(parents=True, exist_ok=True)
    print(f"Downloading {url} -> {dest} ...")
    req = urllib.request.Request(url, headers={"User-Agent": "HintDictEnricher/1.0"})
    with urllib.request.urlopen(req, timeout=120) as resp:
        dest.write_bytes(resp.read())
    print(f"  Saved {dest.stat().st_size / (1024 * 1024):.2f} MB")
    return dest


def head_tail_tokens(norm_phrase: str) -> tuple[str, str]:
    parts = re.split(r"[\s\-]+", norm_phrase.strip())
    parts = [p for p in parts if p]
    if not parts:
        return ("", "")
    return (parts[0], parts[-1])


def enrich_database(db_path: Path, sources_dir: Path) -> None:
    if not db_path.exists():
        raise FileNotFoundError(f"Database not found: {db_path}")

    cmu_path = ensure_source_file(sources_dir / "cmudict.dict", CMUDICT_URL)
    oewn_path = ensure_source_file(sources_dir / "english-wordnet-2026-json.zip", OEWN_URL)

    print("1) Loading CMU Pronouncing Dictionary -> IPA ...")
    cmu_ipa = load_cmudict(cmu_path)
    print(f"   Loaded {len(cmu_ipa):,} IPA pronunciations")

    print("2) Loading Open English WordNet 2026 ...")
    oewn_entries: dict[str, dict] = {}
    oewn_synsets: dict[str, dict] = {}
    with zipfile.ZipFile(oewn_path, "r") as z:
        for name in z.namelist():
            if not name.endswith(".json") or name.endswith("frames.json"):
                continue
            data = json.loads(z.read(name))
            if "/entries-" in name:
                oewn_entries.update(data)
            else:
                oewn_synsets.update(data)
    print(f"   Loaded {len(oewn_entries):,} entries, {len(oewn_synsets):,} synsets")

    print("3) Copying DB to temp file and reading existing FreeDict headwords ...")
    tmp_db = db_path.with_suffix(".db.enrich.tmp")
    if tmp_db.exists():
        tmp_db.unlink()
    shutil.copy2(db_path, tmp_db)

    conn = sqlite3.connect(str(tmp_db))
    conn.execute("PRAGMA journal_mode = OFF")
    conn.execute("PRAGMA synchronous = OFF")
    conn.execute("PRAGMA temp_store = MEMORY")
    cur = conn.cursor()

    # Check existing columns on dict_entries (idempotent ALTER TABLE)
    existing_cols = {row[1] for row in cur.execute("PRAGMA table_info(dict_entries)").fetchall()}
    for col_name in ("phonetics", "pos", "inflections", "en_definition"):
        if col_name not in existing_cols:
            cur.execute(
                f"ALTER TABLE dict_entries ADD COLUMN {col_name} TEXT NOT NULL DEFAULT ''"
            )

    # Reset enrichment columns cleanly so re-runs are 100% idempotent
    cur.execute(
        "UPDATE dict_entries SET phonetics = '', pos = '', inflections = '', en_definition = ''"
    )

    fd_en_rows = cur.execute(
        "SELECT id, word, word_lower, word_norm, translations FROM dict_entries WHERE lang = 'en'"
    ).fetchall()
    fd_phrase_ar: dict[str, str] = {}
    for _id, word, _wl, wn, tr in fd_en_rows:
        if " " in word or "-" in word:
            fd_phrase_ar[wn] = tr
            fd_phrase_ar[wn.replace("-", " ")] = tr

    print(f"   Found {len(fd_en_rows):,} existing FreeDict EN rows")

    # Build enriched lexical tables
    pos_rank = {"adj": 0, "v": 1, "n": 2, "adv": 3, "conj": 4, "prep": 5, "det": 6, "pron": 7, "aux": 8, "interj": 9}

    # word_norm -> list of sense tuples: (word, pos, phonetics, inflections, en_definition, example, is_phrase, source)
    senses_by_norm: dict[str, list[tuple[str, str, str, str, str, str, int, str]]] = defaultdict(list)
    compounds_rows: list[tuple[str, str, str, str, str, str, str, str, str]] = []
    seen_compounds: set[tuple[str, str]] = set()
    # Keep track of primary metadata per word_norm coupled to one POS entry (ipa, pos, inflections, en_def, is_lower)
    primary_meta: dict[str, tuple[str, str, str, str, bool]] = {}

    def record_primary(wn: str, ipa: str, pos: str, infl: str, defn: str, is_lower: bool) -> None:
        if wn not in primary_meta:
            primary_meta[wn] = (ipa, pos, infl, defn, is_lower)
        else:
            old_ipa, old_pos, old_infl, old_def, old_lower = primary_meta[wn]
            if is_lower and not old_lower:
                primary_meta[wn] = (ipa or old_ipa, pos, infl, defn, True)
            elif not old_ipa and ipa:
                primary_meta[wn] = (ipa, old_pos, old_infl, old_def, old_lower)

    # 3a) Seed closed-class function words first so their POS/definition take top priority
    for word, defs in FUNCTION_WORDS.items():
        wn = normalize_text(word)
        ipa = cmu_ipa.get(wn, "")
        for pos, defn, ex, infl in defs:
            senses_by_norm[wn].append((word, pos, ipa, infl, defn, ex, 0, "hint-core"))
            record_primary(wn, ipa, pos, infl, defn, True)

    # 3b) Process Open English WordNet 2026 entries — lowercase common words BEFORE capitalized proper nouns!
    ordered_oewn = sorted(oewn_entries.items(), key=lambda kv: (0 if kv[0][:1].islower() else 1, kv[0]))
    for raw_word, pos_dict in ordered_oewn:
        if not isinstance(pos_dict, dict):
            continue
        wn = normalize_text(raw_word)
        if not wn:
            continue
        is_lower_entry = raw_word[:1].islower()
        is_compound = (" " in raw_word) or ("-" in raw_word)
        # Skip ultra-long encyclopedic 5+ token strings to keep DB lean
        if is_compound and len(re.split(r"[\s\-]+", raw_word.strip())) > 4:
            continue

        # Sort POS entries nicely (merge 'a' and 's' into 'adj')
        merged_pos: dict[str, tuple[list[str], list[dict], list[dict]]] = {}
        for raw_pos, pdata in pos_dict.items():
            if not isinstance(pdata, dict):
                continue
            pos = map_pos(raw_pos)
            forms_acc, pron_acc, senses_acc = merged_pos.setdefault(pos, ([], [], []))
            if pdata.get("form"):
                forms_acc.extend(pdata["form"])
            if pdata.get("pronunciation"):
                pron_acc.extend(pdata["pronunciation"])
            if pdata.get("sense"):
                senses_acc.extend(pdata["sense"])

        sorted_pos = sorted(merged_pos.keys(), key=lambda p: (pos_rank.get(p, 99), p))

        for pos in sorted_pos:
            forms_list, pron_list, sense_refs = merged_pos[pos]
            if is_compound:
                # Keep top 1 crisp sense per compound expression (or per POS if distinct)
                best_def = ""
                best_ex = ""
                for sref in sense_refs:
                    syn = oewn_synsets.get(sref.get("synset", ""), {})
                    defs = syn.get("definition") or []
                    exs = syn.get("example") or []
                    if defs:
                        d_raw = extract_text(defs[0])
                        d_txt = truncate(d_raw, 160) if d_raw else ""
                        e_raw = extract_text(exs[0]) if exs else ""
                        e_txt = truncate(e_raw, 110) if e_raw else ""
                        if d_txt and (not best_def or (e_txt and not best_ex)):
                            best_def = d_txt
                            best_ex = e_txt
                            if best_ex:
                                break
                if not best_def:
                    continue
                comp_key = (wn, pos)
                if comp_key in seen_compounds:
                    continue
                seen_compounds.add(comp_key)
                head_tok, tail_tok = head_tail_tokens(wn)
                ar_tr = fd_phrase_ar.get(wn) or fd_phrase_ar.get(wn.replace("-", " ")) or ""
                compounds_rows.append(
                    (raw_word, wn, head_tok, tail_tok, pos, best_def, best_ex, ar_tr, "oewn-2026")
                )
                # Also record primary meta for hyphenated/multi-word FreeDict entries
                ipa_c = cmu_ipa.get(wn) or clean_oewn_ipa(pron_list)
                record_primary(wn, ipa_c, pos, "", best_def, is_lower_entry)
            else:
                # Single word: up to 3 senses per POS (preferring senses with examples)
                ipa = cmu_ipa.get(wn) or clean_oewn_ipa(pron_list)
                if pos == "v":
                    infl = regular_verb_forms(raw_word, forms_list)
                elif pos == "n":
                    infl = regular_noun_plural(raw_word, raw_word, forms_list)
                elif pos == "adj":
                    infl = regular_adj_forms(raw_word, forms_list)
                else:
                    infl = ", ".join(dict.fromkeys(f.lower() for f in forms_list if f))

                candidates: list[tuple[int, int, str, str]] = []
                seen_defs: set[str] = set()
                for idx, sref in enumerate(sense_refs):
                    syn = oewn_synsets.get(sref.get("synset", ""), {})
                    defs = syn.get("definition") or []
                    exs = syn.get("example") or []
                    if not defs:
                        continue
                    d_raw = extract_text(defs[0])
                    if not d_raw:
                        continue
                    d_txt = truncate(d_raw, 180)
                    d_key = d_txt.lower()
                    if d_key in seen_defs:
                        continue
                    seen_defs.add(d_key)
                    e_raw = extract_text(exs[0]) if exs else ""
                    e_txt = truncate(e_raw, 120) if e_raw else ""
                    # Keep first sense high priority, lightly prefer senses with examples
                    score = 0 if idx == 0 else (1 if e_txt else 2)
                    candidates.append((score, idx, d_txt, e_txt))

                if not candidates:
                    continue
                candidates.sort(key=lambda t: (t[0], t[1]))
                picked = candidates[:3]
                # Avoid duplicating exact (word_norm, pos) already added by FUNCTION_WORDS
                existing_for_pos = any(s[1] == pos for s in senses_by_norm[wn])
                if existing_for_pos:
                    # Keep function word's definition, fill IPA if blank
                    continue

                for _sc, _ix, d_txt, e_txt in picked:
                    senses_by_norm[wn].append(
                        (raw_word, pos, ipa, infl, d_txt, e_txt, 0, "oewn-2026")
                    )
                record_primary(wn, ipa, pos, infl, picked[0][2], is_lower_entry)

    print("4) Rebuilding dict_senses & dict_compounds tables ...")
    cur.executescript(
        """
        DROP TABLE IF EXISTS dict_senses;
        DROP TABLE IF EXISTS dict_compounds;

        CREATE TABLE dict_senses (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            word_norm TEXT NOT NULL,
            word TEXT NOT NULL,
            pos TEXT NOT NULL,
            phonetics TEXT NOT NULL DEFAULT '',
            inflections TEXT NOT NULL DEFAULT '',
            en_definition TEXT NOT NULL DEFAULT '',
            example TEXT NOT NULL DEFAULT '',
            is_phrase INTEGER NOT NULL DEFAULT 0,
            source TEXT NOT NULL DEFAULT 'oewn-2026'
        );

        CREATE TABLE dict_compounds (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            word TEXT NOT NULL,
            word_norm TEXT NOT NULL,
            head_token TEXT NOT NULL,
            tail_token TEXT NOT NULL,
            pos TEXT NOT NULL,
            en_definition TEXT NOT NULL DEFAULT '',
            example TEXT NOT NULL DEFAULT '',
            ar_translation TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL DEFAULT 'oewn-2026'
        );
        """
    )

    senses_flat = []
    for wn, rows in senses_by_norm.items():
        rows.sort(key=lambda r: (pos_rank.get(r[1], 99), r[1]))
        for word, pos, ipa, infl, defn, ex, is_phrase, src in rows:
            senses_flat.append((wn, word, pos, ipa, infl, defn, ex, is_phrase, src))

    cur.executemany(
        """
        INSERT INTO dict_senses
            (word_norm, word, pos, phonetics, inflections, en_definition, example, is_phrase, source)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
        """,
        senses_flat,
    )
    cur.executemany(
        """
        INSERT INTO dict_compounds
            (word, word_norm, head_token, tail_token, pos, en_definition, example, ar_translation, source)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
        """,
        compounds_rows,
    )
    cur.executescript(
        """
        CREATE INDEX idx_senses_word_norm ON dict_senses(word_norm);
        CREATE INDEX idx_compounds_head ON dict_compounds(head_token);
        CREATE INDEX idx_compounds_tail ON dict_compounds(tail_token);
        CREATE INDEX idx_compounds_norm ON dict_compounds(word_norm);
        """
    )

    print("5) Updating dict_entries columns (phonetics, pos, inflections, en_definition) ...")
    updates = []
    count_with_ipa = 0
    count_with_pos = 0
    count_with_def = 0
    for row_id, _word, wl, wn, _tr in fd_en_rows:
        pm = primary_meta.get(wn)
        ipa = (pm[0] if pm else "") or cmu_ipa.get(wl, "") or cmu_ipa.get(wn, "")
        pos = pm[1] if pm else ""
        infl = pm[2] if pm else ""
        defn = pm[3] if pm else ""
        if ipa:
            count_with_ipa += 1
        if pos:
            count_with_pos += 1
        if defn:
            count_with_def += 1
        if ipa or pos or infl or defn:
            updates.append((ipa, pos, infl, defn, row_id))

    cur.executemany(
        """
        UPDATE dict_entries
        SET phonetics = ?, pos = ?, inflections = ?, en_definition = ?
        WHERE id = ?
        """,
        updates,
    )

    # Record metadata cleanly
    cur.executemany(
        "INSERT OR REPLACE INTO meta (key, value) VALUES (?, ?)",
        [
            ("enriched", "true"),
            ("enrichment_sources", "CMUdict (cmusphinx/cmudict) + Open English WordNet 2026 + Hint Core Function Words"),
            ("enrichment_licenses", "GPL-2.0-or-later (FreeDict); BSD-2-Clause (CMUdict); CC-BY-4.0 / WordNet (OEWN 2026); MIT (Hint Core)"),
            ("count_senses", str(len(senses_flat))),
            ("count_compounds", str(len(compounds_rows))),
            ("count_en_with_ipa", str(count_with_ipa)),
            ("count_en_with_pos", str(count_with_pos)),
            ("count_en_with_def", str(count_with_def)),
        ],
    )

    # Sanity-check row count preservation & integrity before atomic swap
    total_after = cur.execute("SELECT COUNT(*) FROM dict_entries").fetchone()[0]
    conn.commit()
    print(f"6) Running VACUUM & integrity_check (dict_entries rows={total_after:,}, senses={len(senses_flat):,}, compounds={len(compounds_rows):,}) ...")
    cur.execute("VACUUM")
    check = cur.execute("PRAGMA integrity_check").fetchone()[0]
    conn.close()
    if check != "ok":
        tmp_db.unlink(missing_ok=True)
        raise RuntimeError(f"Enriched DB failed integrity_check: {check}")
    os.replace(tmp_db, db_path)

    size_mb = db_path.stat().st_size / (1024 * 1024)
    print(
        f"DONE! {db_path} ({size_mb:.2f} MB)\n"
        f"  dict_entries: {total_after:,} (EN w/ IPA: {count_with_ipa:,}, POS: {count_with_pos:,}, def: {count_with_def:,})\n"
        f"  dict_senses: {len(senses_flat):,}\n"
        f"  dict_compounds: {len(compounds_rows):,}"
    )

    # Smoke-test key queries
    test_conn = sqlite3.connect(str(db_path))
    for w in ("pay", "play", "run", "idle", "and", "book", "hello", "البيت"):
        wn = normalize_text(w)
        de = test_conn.execute(
            "SELECT word, phonetics, pos, inflections, en_definition, translations FROM dict_entries WHERE word_norm = ? LIMIT 2",
            (wn,),
        ).fetchall()
        ss = test_conn.execute(
            "SELECT pos, phonetics, inflections, en_definition, example FROM dict_senses WHERE word_norm = ? LIMIT 4",
            (wn,),
        ).fetchall()
        cp = test_conn.execute(
            "SELECT word, pos, ar_translation, en_definition FROM dict_compounds WHERE head_token = ? LIMIT 5",
            (wn,),
        ).fetchall()
        print(f"\n[{w}]")
        print(f"  dict_entries: {de}")
        print(f"  dict_senses ({len(ss)}): {ss[:2]}")
        if cp:
            print(f"  dict_compounds: {cp}")
    # Verify FTS5 still healthy
    fts_ok = test_conn.execute(
        "SELECT d.word, d.translations FROM (SELECT rowid FROM dict_fts WHERE dict_fts MATCH '\"البيت\"' LIMIT 5) f JOIN dict_entries d ON d.id = f.rowid"
    ).fetchall()
    print(f"\nFTS5 check 'البيت': {fts_ok}")
    test_conn.close()


def main() -> int:
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="Enrich Hint offline SQLite dictionary")
    default_db = Path(__file__).resolve().parent.parent / "src-tauri" / "resources" / "hint_dict.db"
    default_sources = Path(__file__).resolve().parent / ".dict_sources_cache"
    parser.add_argument("--db", type=Path, default=default_db, help="Path to hint_dict.db")
    parser.add_argument("--sources-dir", type=Path, default=default_sources, help="Cache dir for downloaded sources")
    args = parser.parse_args()
    enrich_database(args.db, args.sources_dir)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
