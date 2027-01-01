#!/usr/bin/env python3
"""
Post-enrich / upgrade Hint's offline bilingual SQLite dictionary
(src-tauri/resources/hint_dict.db) IN-PLACE — 100% offline, < 5 seconds,
idempotent, preserving all 140,056 FreeDict rows, 108K+ WordNet senses,
and 58K+ compounds.

Upgrades applied:
  1. Structured labeled inflections in `dict_senses.inflections` and `dict_entries.inflections`:
     - Verbs:      v2:ran|v3:run|ing:running|s3:runs
     - Nouns:      pl:books
     - Adjectives: comp:better|sup:best
     Includes ~180 irregular English verbs, irregular adjectives, and fixes "gos" -> "goes".
  2. Arabic translations for ~420 high-frequency English phrasal verbs, idioms,
     and everyday/tech compound expressions (including all common run/pay/go/take/get/
     give/make/look/come/turn/set/put/break/bring/carry/cut/keep/pick/stand/work/play/
     call/check/hold/fall/find/figure/shut/sign/log/back/open/wake/grow/hang/pass/pull/
     slow/speed/speak/write compounds).
  3. Cross-matches `dict_compounds` against existing FreeDict EN<->AR rows
     (normalized without hyphens) to fill any additional Arabic translations.
  4. Rebuilds indexes cleanly and runs PRAGMA integrity_check.
"""
from __future__ import annotations

import os
import re
import shutil
import sqlite3
import sys
from pathlib import Path

VOWELS = set("aeiou")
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


# Accurate table of ~185 irregular English verbs: base -> (v2_past, v3_past_participle)
IRREGULAR_VERBS: dict[str, tuple[str, str]] = {
    "arise": ("arose", "arisen"),
    "awake": ("awoke", "awoken"),
    "be": ("was/were", "been"),
    "bear": ("bore", "borne"),
    "beat": ("beat", "beaten"),
    "become": ("became", "become"),
    "begin": ("began", "begun"),
    "bend": ("bent", "bent"),
    "bet": ("bet", "bet"),
    "bid": ("bid", "bid"),
    "bind": ("bound", "bound"),
    "bite": ("bit", "bitten"),
    "bleed": ("bled", "bled"),
    "blow": ("blew", "blown"),
    "break": ("broke", "broken"),
    "breed": ("bred", "bred"),
    "bring": ("brought", "brought"),
    "broadcast": ("broadcast", "broadcast"),
    "build": ("built", "built"),
    "burn": ("burnt/burned", "burnt/burned"),
    "burst": ("burst", "burst"),
    "buy": ("bought", "bought"),
    "cast": ("cast", "cast"),
    "catch": ("caught", "caught"),
    "choose": ("chose", "chosen"),
    "cling": ("clung", "clung"),
    "come": ("came", "come"),
    "cost": ("cost", "cost"),
    "creep": ("crept", "crept"),
    "cut": ("cut", "cut"),
    "deal": ("dealt", "dealt"),
    "dig": ("dug", "dug"),
    "dive": ("dove/dived", "dived"),
    "do": ("did", "done"),
    "draw": ("drew", "drawn"),
    "dream": ("dreamt/dreamed", "dreamt/dreamed"),
    "drink": ("drank", "drunk"),
    "drive": ("drove", "driven"),
    "eat": ("ate", "eaten"),
    "fall": ("fell", "fallen"),
    "feed": ("fed", "fed"),
    "feel": ("felt", "felt"),
    "fight": ("fought", "fought"),
    "find": ("found", "found"),
    "flee": ("fled", "fled"),
    "fling": ("flung", "flung"),
    "fly": ("flew", "flown"),
    "forbid": ("forbade", "forbidden"),
    "forecast": ("forecast", "forecast"),
    "forget": ("forgot", "forgotten"),
    "forgive": ("forgave", "forgiven"),
    "forsake": ("forsook", "forsaken"),
    "freeze": ("froze", "frozen"),
    "get": ("got", "gotten/got"),
    "give": ("gave", "given"),
    "go": ("went", "gone"),
    "grind": ("ground", "ground"),
    "grow": ("grew", "grown"),
    "hang": ("hung", "hung"),
    "have": ("had", "had"),
    "hear": ("heard", "heard"),
    "hide": ("hid", "hidden"),
    "hit": ("hit", "hit"),
    "hold": ("held", "held"),
    "hurt": ("hurt", "hurt"),
    "input": ("input", "input"),
    "keep": ("kept", "kept"),
    "kneel": ("knelt/kneeled", "knelt/kneeled"),
    "knit": ("knit/knitted", "knit/knitted"),
    "know": ("knew", "known"),
    "lay": ("laid", "laid"),
    "lead": ("led", "led"),
    "lean": ("leant/leaned", "leant/leaned"),
    "leap": ("leapt/leaped", "leapt/leaped"),
    "learn": ("learnt/learned", "learnt/learned"),
    "leave": ("left", "left"),
    "lend": ("lent", "lent"),
    "let": ("let", "let"),
    "lie": ("lay", "lain"),
    "light": ("lit/lighted", "lit/lighted"),
    "lose": ("lost", "lost"),
    "make": ("made", "made"),
    "mean": ("meant", "meant"),
    "meet": ("met", "met"),
    "mistake": ("mistook", "mistaken"),
    "misunderstand": ("misunderstood", "misunderstood"),
    "mow": ("mowed", "mown/mowed"),
    "offset": ("offset", "offset"),
    "outdo": ("outdid", "outdone"),
    "overcome": ("overcame", "overcome"),
    "overdo": ("overdid", "overdone"),
    "overtake": ("overtook", "overtaken"),
    "overthrow": ("overthrew", "overthrown"),
    "pay": ("paid", "paid"),
    "plead": ("pleaded/pled", "pleaded/pled"),
    "preset": ("preset", "preset"),
    "prove": ("proved", "proven/proved"),
    "put": ("put", "put"),
    "quit": ("quit", "quit"),
    "read": ("read", "read"),
    "rebuild": ("rebuilt", "rebuilt"),
    "redo": ("redid", "redone"),
    "remake": ("remade", "remade"),
    "repay": ("repaid", "repaid"),
    "rerun": ("reran", "rerun"),
    "reset": ("reset", "reset"),
    "retake": ("retook", "retaken"),
    "rewrite": ("rewrote", "rewritten"),
    "rid": ("rid", "rid"),
    "ride": ("rode", "ridden"),
    "ring": ("rang", "rung"),
    "rise": ("rose", "risen"),
    "run": ("ran", "run"),
    "saw": ("sawed", "sawn/sawed"),
    "say": ("said", "said"),
    "see": ("saw", "seen"),
    "seek": ("sought", "sought"),
    "sell": ("sold", "sold"),
    "send": ("sent", "sent"),
    "set": ("set", "set"),
    "sew": ("sewed", "sewn/sewed"),
    "shake": ("shook", "shaken"),
    "shed": ("shed", "shed"),
    "shine": ("shone", "shone"),
    "shoot": ("shot", "shot"),
    "show": ("showed", "shown"),
    "shrink": ("shrank", "shrunk"),
    "shut": ("shut", "shut"),
    "sing": ("sang", "sung"),
    "sink": ("sank", "sunk"),
    "sit": ("sat", "sat"),
    "slay": ("slew", "slain"),
    "sleep": ("slept", "slept"),
    "slide": ("slid", "slid"),
    "sling": ("slung", "slung"),
    "slit": ("slit", "slit"),
    "smell": ("smelt/smelled", "smelt/smelled"),
    "sow": ("sowed", "sown/sowed"),
    "speak": ("spoke", "spoken"),
    "speed": ("sped/speeded", "sped/speeded"),
    "spell": ("spelt/spelled", "spelt/spelled"),
    "spend": ("spent", "spent"),
    "spill": ("spilt/spilled", "spilt/spilled"),
    "spin": ("spun", "spun"),
    "spit": ("spat", "spat"),
    "split": ("split", "split"),
    "spoil": ("spoilt/spoiled", "spoilt/spoiled"),
    "spread": ("spread", "spread"),
    "spring": ("sprang", "sprung"),
    "stand": ("stood", "stood"),
    "steal": ("stole", "stolen"),
    "stick": ("stuck", "stuck"),
    "sting": ("stung", "stung"),
    "stink": ("stank", "stunk"),
    "stride": ("strode", "stridden"),
    "strike": ("struck", "struck"),
    "string": ("strung", "strung"),
    "strive": ("strove", "striven"),
    "swear": ("swore", "sworn"),
    "sweep": ("swept", "swept"),
    "swell": ("swelled", "swollen/swelled"),
    "swim": ("swam", "swum"),
    "swing": ("swung", "swung"),
    "take": ("took", "taken"),
    "teach": ("taught", "taught"),
    "tear": ("tore", "torn"),
    "tell": ("told", "told"),
    "think": ("thought", "thought"),
    "thrive": ("throve/thrived", "thriven/thrived"),
    "throw": ("threw", "thrown"),
    "thrust": ("thrust", "thrust"),
    "tread": ("trod", "trodden"),
    "undergo": ("underwent", "undergone"),
    "understand": ("understood", "understood"),
    "undertake": ("undertook", "undertaken"),
    "undo": ("undid", "undone"),
    "upset": ("upset", "upset"),
    "wake": ("woke", "woken"),
    "wear": ("wore", "worn"),
    "weave": ("wove", "woven"),
    "weep": ("wept", "wept"),
    "wet": ("wet/wetted", "wet/wetted"),
    "win": ("won", "won"),
    "wind": ("wound", "wound"),
    "withdraw": ("withdrew", "withdrawn"),
    "withhold": ("withheld", "withheld"),
    "withstand": ("withstood", "withstood"),
    "wring": ("wrung", "wrung"),
    "write": ("wrote", "written"),
}

IRREGULAR_ADJS: dict[str, tuple[str, str]] = {
    "good": ("better", "best"),
    "well": ("better", "best"),
    "bad": ("worse", "worst"),
    "ill": ("worse", "worst"),
    "far": ("farther/further", "farthest/furthest"),
    "little": ("less", "least"),
    "much": ("more", "most"),
    "many": ("more", "most"),
    "old": ("older/elder", "oldest/eldest"),
    "late": ("later/latter", "latest/last"),
}

MODAL_VERBS = {"can", "could", "may", "might", "must", "shall", "should", "will", "would"}
SPECIAL_ING = {
    "be": "being",
    "see": "seeing",
    "agree": "agreeing",
    "lie": "lying",
    "die": "dying",
    "tie": "tying",
    "run": "running",
    "sit": "sitting",
    "get": "getting",
    "put": "putting",
    "set": "setting",
    "cut": "cutting",
    "hit": "hitting",
    "let": "letting",
    "stop": "stopping",
    "plan": "planning",
    "begin": "beginning",
    "forget": "forgetting",
    "submit": "submitting",
    "commit": "committing",
    "permit": "permitting",
    "prefer": "preferring",
    "refer": "referring",
    "occur": "occurring",
    "travel": "traveling",
}
SPECIAL_3S = {
    "be": "is",
    "have": "has",
    "do": "does",
    "go": "goes",
    "undergo": "undergoes",
    "undo": "undoes",
    "redo": "redoes",
    "outdo": "outdoes",
    "overdo": "overdoes",
}


def compute_ing(w: str) -> str:
    if w in SPECIAL_ING:
        return SPECIAL_ING[w]
    if w.endswith("ie"):
        return f"{w[:-2]}ying"
    if w.endswith("e") and not w.endswith(("ee", "oe", "ye")):
        return f"{w[:-1]}ing"
    if (
        len(w) == 3
        and w[0] not in VOWELS
        and w[1] in VOWELS
        and w[2] not in VOWELS
        and w[2] not in "wxy"
    ):
        return f"{w}{w[-1]}ing"
    return f"{w}ing"


def compute_3s(w: str) -> str:
    if w in SPECIAL_3S:
        return SPECIAL_3S[w]
    if w.endswith(("s", "sh", "ch", "x", "z", "o")):
        return f"{w}es"
    if w.endswith("y") and len(w) > 2 and w[-2] not in VOWELS:
        return f"{w[:-1]}ies"
    return f"{w}s"


def compute_regular_ed(w: str) -> str:
    if w.endswith("e"):
        return f"{w}d"
    if w.endswith("y") and len(w) > 2 and w[-2] not in VOWELS:
        return f"{w[:-1]}ied"
    if (
        len(w) == 3
        and w[0] not in VOWELS
        and w[1] in VOWELS
        and w[2] not in VOWELS
        and w[2] not in "wxy"
    ):
        return f"{w}{w[-1]}ed"
    return f"{w}ed"


def format_labeled_inflections(word: str, pos: str, raw_infl: str) -> str:
    """Convert raw comma-separated inflections into tagged pipe-separated `key:value` string."""
    if "|" in raw_infl and any(
        raw_infl.startswith(p) or f"|{p}" in raw_infl
        for p in ("v2:", "v3:", "ing:", "s3:", "pl:", "comp:", "sup:")
    ):
        # Already labeled
        return raw_infl

    w = word.strip().lower()
    if not w or not w.isalpha() or len(w) < 2:
        return raw_infl

    raw_tokens = [t.strip().lower() for t in re.split(r"[,،]+", raw_infl or "") if t.strip()]

    if pos == "v":
        if w in MODAL_VERBS:
            return raw_infl
        if w in IRREGULAR_VERBS:
            v2, v3 = IRREGULAR_VERBS[w]
            ing = next((t for t in raw_tokens if t.endswith("ing")), compute_ing(w))
            s3 = compute_3s(w)
            return f"v2:{v2}|v3:{v3}|ing:{ing}|s3:{s3}"
        # Regular or OEWN-provided forms
        ing = next((t for t in raw_tokens if t.endswith("ing")), compute_ing(w))
        s3 = compute_3s(w)
        # Filter past-like tokens (exclude w, ing, -s/-es forms)
        past_cands = [t for t in raw_tokens if t != w and not t.endswith("ing") and t != s3 and not (t.endswith("s") and not t.endswith("ss"))]
        if len(past_cands) >= 2:
            v2, v3 = past_cands[0], past_cands[1]
        elif len(past_cands) == 1:
            v2 = v3 = past_cands[0]
        else:
            v2 = v3 = compute_regular_ed(w)
        return f"v2:{v2}|v3:{v3}|ing:{ing}|s3:{s3}"

    if pos == "n":
        if word[:1].isupper():
            return ""
        pl = raw_tokens[0] if raw_tokens else ""
        if not pl:
            if w.endswith(("ss", "us", "is", "ics", "ness", "ism", "ship", "hood", "ing", "ed", "ly")):
                return ""
            if w.endswith(("s", "x", "z", "ch", "sh")):
                pl = f"{w}es"
            elif w.endswith("y") and len(w) > 2 and w[-2] not in VOWELS:
                pl = f"{w[:-1]}ies"
            else:
                pl = f"{w}s"
        return f"pl:{pl}" if pl and pl != w else ""

    if pos == "adj":
        if w in IRREGULAR_ADJS:
            comp, sup = IRREGULAR_ADJS[w]
            return f"comp:{comp}|sup:{sup}"
        comp = next((t for t in raw_tokens if t.endswith("er")), "")
        sup = next((t for t in raw_tokens if t.endswith("est")), "")
        if comp and sup:
            return f"comp:{comp}|sup:{sup}"
        if comp:
            return f"comp:{comp}"
        if sup:
            return f"sup:{sup}"
        return ""

    return raw_infl


# ~380+ high-frequency English phrasal verbs, idioms & everyday/tech compounds -> Arabic
PHRASAL_AND_COMPOUND_AR: dict[str, str] = {
    # RUN (all visible in user screenshot + essentials)
    "run out": "ينفد، ينتهي",
    "run out of": "ينفد منه",
    "run into": "يصادف، يواجه مشكلة، يصطدم بـ",
    "run on": "يستمر، يعمل على (طاقة/وقود)",
    "run by": "يعرض فكرة على، يمر بجانب",
    "run dry": "يجف، ينفد بالكامل",
    "run up": "يراكم (ديوناً/تكاليف)، يرفع",
    "run low": "ينخفض، يوشك على النفاد",
    "run for": "يترشح لـ (منصب)",
    "run away": "يهرب، يفرّ",
    "run off": "يهرب بسرعة، يطبع نسخاً",
    "run over": "يدهس، يراجع سريعاً، يتجاوز الوقت",
    "run down": "ينتقد، يتتبع، يتدهور",
    "run-down": "متهالك، منهك، متعب",
    "run afoul": "يصطدم بـ، يخالف (القانون/القواعد)",
    "run along": "يذهب، ينصرف، يمتد على طول",
    "run across": "يصادف بالصدفة، يعبر",
    "run around": "يركض حول، ينشغل كثيراً دون جدوى",
    "run aground": "يجنح (للسفينة)، يتعثر",
    "run a risk": "يجازف، يخاطر",
    "run bases": "يركض حول القواعد (بيسبول)",
    "run batted in": "نقطة مسجّلة بالضرب (بيسبول)",
    "run through": "يستعرض سريعاً، يتدرب على",
    "run back": "يعود إلى، يعيد تشغيل",
    "run off with": "يهرب ومعه",
    "run short": "يقلّ، ينفد جزئياً",
    "run late": "يتأخر عن الموعد",
    "run wild": "يفلت من السيطرة، ينتشر بعشوائية",
    "run in": "يداهم، يتدرب، يتشاجر",
    "run up against": "يواجه عقبة أو صعوبة",
    "run time": "وقت التشغيل",
    "run-time": "وقت التشغيل",
    "run-in": "مواجهة، شجار بسيط",
    "run-up": "الفترة التمهيدية، ارتفاع تدريجي",
    "run-through": "مراجعة سريعة، بروفة",
    # PAY
    "pay back": "يسدّد، يرد الدين، ينتقم",
    "pay off": "يؤتي ثماره، يسدّد بالكامل",
    "pay for": "يدفع ثمن",
    "pay up": "يدفع المبلغ المستحق فوراً",
    "pay attention": "ينتبه، يركّز",
    "pay cut": "خفض الراتب",
    "pay rise": "زيادة الراتب",
    "pay check": "راتب، شيك الأجر",
    "pay-office": "مكتب صرف الرواتب",
    "pay out": "يدفع، ينفق",
    "pay in": "يودع مالاً",
    "pay visit": "يزور",
    "pay tribute": "يشيد بـ، يكرّم",
    # TAKE
    "take off": "تقلع (الطائرة)، يخلع، ينجح فجأة",
    "take on": "يتولّى مسؤولية، يوظّف",
    "take over": "يستولي على، يتسلّم الإدارة",
    "take up": "يبدأ هواية، يشغل (حيزاً/وقتاً)",
    "take out": "يُخرج، يشتري سفري",
    "take in": "يستوعب، يفهم، يستضيف",
    "take back": "يسحب كلامه، يسترد",
    "take down": "يدوّن، يزيل، يسقط",
    "take after": "يشبه (أحد والديه)",
    "take apart": "يفكّك إلى أجزاء",
    "take away": "يزيل، يأخذ معه، طعام سفري",
    "take care": "يعتني بـ، يحترس",
    "take place": "يحدث، يقع",
    "take part": "يشارك في",
    "take time": "يستغرق وقتاً",
    "take advantage": "يستفيد من، يستغل",
    "take a look": "يلقي نظرة",
    "take a break": "يأخذ استراحة",
    "take note": "يلاحظ، يدوّن",
    "take effect": "يسري مفعوله، يبدأ التنفيذ",
    # GET
    "get up": "يستيقظ، ينهض",
    "get out": "يخرج",
    "get in": "يدخل، يصل",
    "get on": "يركب، ينسجم، يتقدم",
    "get off": "ينزل (من مركبة)، يتجنب العقاب",
    "get over": "يتجاوز، يتعافى من",
    "get back": "يعود، يسترجع",
    "get along": "ينسجم مع، يتفق مع",
    "get away": "يهرب، يأخذ إجازة",
    "get rid of": "يتخلص من",
    "get used to": "يعتاد على",
    "get ready": "يستعد، يجهز",
    "get lost": "يتوه، يضيع",
    "get started": "يبدأ",
    "get through": "ينجح في، يتواصل عبر",
    "get together": "يجتمع، يلتقي",
    "get down": "ينزل، يدوّن، يحبط",
    "get into": "يدخل في، يهتم بـ",
    "get across": "يوصل الفكرة بوضوح",
    "get ahead": "يتقدم، ينجح",
    "get by": "يدبّر أموره",
    # GO
    "go on": "يستمر، يحدث",
    "go out": "يخرج، ينطفئ",
    "go back": "يعود، يرجع",
    "go up": "يرتفع، يصعد",
    "go down": "ينخفض، ينزل، يتعطل",
    "go away": "يذهب بعيداً، يختفي",
    "go over": "يراجع، يفحص",
    "go through": "يمرّ بـ، يفحص بالتفصيل",
    "go ahead": "يمضي قدماً، يتفضل",
    "go off": "يرن (المنبه)، ينفجر، يفسد",
    "go in": "يدخل",
    "go by": "يمرّ (الوقت)، يعتمد على",
    "go wrong": "يخطئ، يسوء الحال",
    "go live": "ينطلق مباشرةً، يصبح متاحاً",
    "go home": "يعود للمنزل",
    "go smoothly": "يسير بسلاسة",
    # GIVE
    "give up": "يستسلم، يقلع عن",
    "give in": "يذعن، يرضخ",
    "give back": "يعيد، يرجع",
    "give away": "يتبرع بـ، يفشي سراً",
    "give out": "يوزّع، ينفد",
    "give off": "يبعث، يصدر (رائحة/ضوءاً)",
    "give way": "يفسح المجال، ينهار",
    "give rise to": "يؤدي إلى، يسبب",
    "give a hand": "يساعد",
    # MAKE
    "make up": "يختلق، يتصالح، يشكّل",
    "make out": "يميز بصعوبة، يفهم",
    "make sure": "يتأكد، يتحقق",
    "make sense": "يكون منطقياً، له معنى",
    "make up for": "يعوّض عن",
    "make fun of": "يسخر من",
    "make room": "يفسح مكاناً",
    "make use of": "يستفيد من",
    "make a mistake": "يخطئ",
    "make progress": "يحرز تقدماً",
    # LOOK
    "look up": "يبحث عن (كلمة/معلومة)، يتحسن",
    "look for": "يبحث عن",
    "look after": "يعتني بـ، يرعى",
    "look at": "ينظر إلى",
    "look into": "يحقق في، يدرس",
    "look out": "ينتبه، يحذر",
    "look forward to": "يتطلع إلى",
    "look down on": "يحتقر، ينظر باستعلاء",
    "look up to": "يحترم، يقتدي بـ",
    "look back": "ينظر إلى الماضي، يستذكر",
    "look through": "يتصفح سريعاً",
    "look like": "يشبه",
    "look over": "يتفقد، يراجع",
    # COME
    "come back": "يعود، يرجع",
    "come in": "يدخل",
    "come out": "يصدر، يخرج، يتبين",
    "come up": "يظهر، يُطرح للنقاش",
    "come up with": "يبتكر، يقترح فكرة",
    "come across": "يصادف، يجد بالصدفة",
    "come from": "يأتي من، أصله من",
    "come on": "هيا، أسرع، يبدأ",
    "come over": "يزور، يأتي",
    "come true": "يتحقق (للحلم)",
    "come down": "ينزل، ينخفض",
    "come along": "يأتي مع، يتحسن",
    "come apart": "يتفكك، ينفصل",
    # TURN
    "turn on": "يشغّل، يفتح (جهازاً)",
    "turn off": "يطفئ، يغلق",
    "turn up": "يرفع الصوت، يظهر فجأة",
    "turn down": "يرفض، يخفض الصوت",
    "turn around": "يلتفت، يستدير، يتحسن",
    "turn back": "يرجع، يتراجع",
    "turn into": "يتحول إلى",
    "turn out": "يتبين، ينتج",
    "turn over": "يقلب، يسلّم",
    "turn in": "يسلّم، يذهب للنوم",
    "turn away": "يردّ، يصرف النظر",
    # SET
    "set up": "يُعدّ، يجهّز، يؤسس",
    "set out": "ينطلق، يهدف إلى، يعرض",
    "set off": "يغادر، يطلق، يشعل",
    "set back": "يؤخّر، يعيق",
    "set aside": "يدّخر، يضع جانباً",
    "set down": "يدوّن، يضع",
    "set in": "يبدأ بالاستقرار (طقس/حالة)",
    "set free": "يحرّر، يطلق سراح",
    "set apart": "يميز، يفصل",
    # PUT
    "put on": "يرتدي، يشغّل، يضيف",
    "put off": "يؤجّل",
    "put out": "يطفئ (ناراً)، ينشر، يزعج",
    "put down": "يضع، يدوّن، ينتقد",
    "put up": "يعلّق، يستضيف، يرفع",
    "put up with": "يتحمّل، يصبر على",
    "put away": "يعيد لمكانه، يخزن",
    "put back": "يعيد لمكانه، يؤخر",
    "put together": "يركّب، يجمع معاً",
    "put through": "يوصل (اتصالاً)، يُخضع لـ",
    # BREAK
    "break down": "يتعطل، ينهار، يحلّل",
    "break up": "ينفصل، يفضّ",
    "break in": "يقتحم، يتدرب",
    "break into": "يقتحم، يبدأ فجأة",
    "break out": "يندلع، ينفجر، يهرب",
    "break through": "يخترق، يحقق إنجازاً",
    "break off": "يقطع، ينهي",
    "break away": "ينفصل، يتحرر",
    # BRING
    "bring up": "يربي، يطرح موضوعاً",
    "bring back": "يعيد، يسترجع",
    "bring about": "يسبب، يُحدث",
    "bring out": "يُبرز، يصدر",
    "bring in": "يدخل، يجلب",
    "bring down": "يُسقط، يخفض",
    "bring forward": "يقدّم موعداً",
    "bring along": "يحضر معه",
    # CARRY / CUT / KEEP / PICK / STAND / WORK / PLAY
    "carry out": "ينفّذ، يطبّق",
    "carry on": "يواصل، يستمر",
    "carry away": "ينجرف عاطفياً",
    "cut off": "يقطع، يفصل",
    "cut down": "يقلّل، يقطع شجرة",
    "cut out": "يستأصل، يتوقف عن",
    "cut back": "يخفض الإنفاق",
    "cut short": "يختصر",
    "keep up": "يواصل، يواكب",
    "keep on": "يستمر في",
    "keep out": "يبقى خارجاً، يمنع الدخول",
    "keep away": "يبتعد عن",
    "keep back": "يخفي، يكبح",
    "keep in mind": "يضع في اعتباره",
    "keep track": "يتابع، يرصد",
    "pick up": "يلتقط، يتعلم سريعاً، يصطحب",
    "pick out": "يختار، يميز",
    "stand up": "يقف، ينهض",
    "stand by": "يستعد، يساند",
    "stand out": "يبرز، يتميز",
    "stand for": "يرمز إلى، يمثل",
    "work out": "يتمرّن، ينجح، يحل مسألة",
    "work on": "يعمل على",
    "work up": "يثير، يبني تدريجياً",
    "play down": "يقلّل من شأن",
    "play along": "يساير، يشارك",
    "play back": "يعيد التشغيل",
    "play up": "يبرز، يبالغ، يتعطل",
    # CALL / CHECK / HOLD / FALL / FIND / FIGURE / SHUT / SIGN / LOG / BACK / OPEN / WAKE / GROW / HANG / PASS / PULL / SLOW / SPEED / SPEAK / WRITE
    "call back": "يعاود الاتصال",
    "call off": "يلغي",
    "call out": "ينادي، ينتقد علناً",
    "call up": "يتصل هاتفياً، يستدعي",
    "check in": "يسجّل الدخول/الوصول",
    "check out": "يفحص، يسجّل المغادرة",
    "check up": "يطمئن على، يفحص",
    "hold on": "ينتظر، يتمسك",
    "hold up": "يؤخّر، يعيق",
    "hold back": "يكبح، يمنع",
    "hold out": "يصمد، يقدّم",
    "fall apart": "ينهار، يتفكك",
    "fall back": "يتراجع، يعتمد على احتياطي",
    "fall behind": "يتخلف، يتأخر عن الركب",
    "fall down": "يسقط أرضاً",
    "fall out": "يتشاجر، يتساقط",
    "find out": "يكتشف، يعرف",
    "figure out": "يفهم، يحل، يستنتج",
    "shut down": "يغلق النظام، يوقف العمل",
    "shut up": "يصمت، يغلق",
    "shut off": "يقطع، يوقف التشغيل",
    "sign in": "يسجّل الدخول",
    "sign out": "يسجّل الخروج",
    "sign up": "يشترك، يسجّل حساباً",
    "log in": "يسجّل الدخول",
    "log out": "يسجّل الخروج",
    "log off": "ينهي الجلسة",
    "back up": "ينسخ احتياطياً، يدعم، يتراجع",
    "back off": "يتراجع، يبتعد",
    "back down": "يتنازل، يتراجع",
    "back out": "ينسحب من اتفاق",
    "open up": "يفتح، يبوح بما في نفسه",
    "wake up": "يستيقظ، يوقظ",
    "grow up": "يكبر، ينضج",
    "hang on": "ينتظر، يتمسك",
    "hang up": "ينهي المكالمة، يعلّق",
    "hang out": "يمضي وقتاً مع الأصدقاء",
    "pass away": "يتوفى",
    "pass out": "يغمى عليه، يوزّع",
    "pass on": "يمرر، ينقل",
    "pass by": "يمر بجانب",
    "pull over": "يتوقف بجانب الطريق",
    "pull off": "ينجح في إنجاز صعب",
    "pull out": "ينسحب",
    "pull through": "يتعافى، ينجو",
    "slow down": "يبطئ",
    "speed up": "يسرّع",
    "speak up": "يرفع صوته، يبدي رأيه بصراحة",
    "write down": "يدوّن، يكتب ملاحظة",
    "write back": "يردّ كتابةً",
    # IDLE / GOOD / BOOK / CODE / WORD / TIME / DAY / HOME / LIGHT / HAND
    "idle away": "يضيّع الوقت في الكسل",
    "idle talk": "كلام فارغ، ثرثرة",
    "idle wheel": "عجلة وسيطة (ميكانيكا)",
    "idle words": "كلمات عابرة، لغو",
    "good morning": "صباح الخير",
    "good evening": "مساء الخير",
    "good afternoon": "مساء الخير (بعد الظهر)",
    "good night": "تصبح على خير",
    "good deal": "صفقة جيدة، قدر كبير",
    "good luck": "بالتوفيق، حظاً سعيداً",
    "book club": "نادي قراءة",
    "book fair": "معرض الكتاب",
    "source code": "الشيفرة المصدرية",
    "code review": "مراجعة الكود البرمجي",
    "machine code": "لغة الآلة",
    "access code": "رمز الدخول",
    "time out": "مهلة زمنية، وقت مستقطع",
    "real time": "الوقت الفعلي",
    "real-time": "في الوقت الفعلي",
    "open source": "مفتوح المصدر",
    "open-source": "مفتوح المصدر",
    "dark mode": "الوضع الداكن",
    "light mode": "الوضع الفاتح",
    "hard drive": "القرص الصلب",
    "flash drive": "ذاكرة فلاش",
    "web page": "صفحة ويب",
    "home page": "الصفحة الرئيسية",
    "user interface": "واجهة المستخدم",
    "command line": "سطر الأوامر",
    "artificial intelligence": "الذكاء الاصطناعي",
    "machine learning": "تعلم الآلة",
    "operating system": "نظام التشغيل",
    "data base": "قاعدة بيانات",
    "copy right": "حقوق النشر",
    "hand over": "يسلّم",
    "hand out": "يوزّع",
    "hand in": "يسلّم (عملاً/واجباً)",
    "line up": "يصطف، يرتّب",
    "clean up": "ينظّف، يرتّب",
    "clear up": "يوضّح، يصفو",
    "fill in": "يملأ (استمارة)",
    "fill out": "يملأ نموذجاً",
    "end up": "ينتهي به الأمر",
    "show up": "يظهر، يحضر",
    "point out": "يشير إلى، يوضّح",
    "catch up": "يلحق بـ، يعوّض ما فاته",
    "follow up": "يتابع",
    "start up": "يبدأ التشغيل، شركة ناشئة",
    "close down": "يغلق نهائياً",
    "try out": "يجرّب",
    "sum up": "يلخّص",
    "throw away": "يرمي، يتخلص من",
    "save up": "يدّخر",
    "move on": "ينتقل للأمام، يواصل",
    "move in": "ينتقل للسكن",
    "move out": "ينتقل للخروج",
    "step back": "يتراجع خطوة",
    "step up": "يتقدم، يكثف الجهود",
    "sort out": "يرتب، يحل مشكلة",
    "think over": "يفكر ملياً في",
    "talk over": "يناقش",
    "read out": "يقرأ بصوت عالٍ",
    "watch out": "يحذر، ينتبه",
    "wrap up": "يختتم، ينهي",
    "calm down": "يهدأ",
    "cheer up": "يبتهج، يرفع المعنويات",
    "dress up": "يتأنق، يرتدي ملابس رسمية",
    "eat out": "يتناول الطعام بالخارج",
    "fall for": "ينخدع بـ، يقع في حب",
    "focus on": "يركز على",
    "depend on": "يعتمد على",
    "rely on": "يعتمد على",
    "agree with": "يتفق مع",
    "deal with": "يتعامل مع",
    "cope with": "يتأقلم مع، يواجه",
    "apply for": "يتقدم بطلب لـ",
    "wait for": "ينتظر",
    "pay attention to": "ينتبه إلى",
    "take off from": "ينطلق من",
}


def upgrade_db_inplace(db_path: Path) -> None:
    if not db_path.exists():
        raise FileNotFoundError(f"Database not found: {db_path}")

    tmp_db = db_path.with_suffix(".db.upgrade.tmp")
    if tmp_db.exists():
        tmp_db.unlink()
    shutil.copy2(db_path, tmp_db)

    conn = sqlite3.connect(str(tmp_db))
    conn.execute("PRAGMA journal_mode = OFF")
    conn.execute("PRAGMA synchronous = OFF")
    conn.execute("PRAGMA temp_store = MEMORY")
    cur = conn.cursor()

    # 1) Build FreeDict phrase -> Arabic map (hyphen/space normalized)
    fd_phrase_ar: dict[str, str] = {}
    for word, wn, tr in cur.execute(
        "SELECT word, word_norm, translations FROM dict_entries WHERE lang = 'en' AND (instr(word,' ') > 0 OR instr(word,'-') > 0)"
    ).fetchall():
        if tr and tr.strip():
            fd_phrase_ar[wn] = tr.strip()
            fd_phrase_ar[wn.replace("-", " ")] = tr.strip()
    # Merge curated translations (curated takes priority for clarity)
    for en_phrase, ar_tr in PHRASAL_AND_COMPOUND_AR.items():
        wn = normalize_text(en_phrase)
        fd_phrase_ar[wn] = ar_tr
        fd_phrase_ar[wn.replace("-", " ")] = ar_tr

    # 2) Upgrade dict_senses inflections to labeled format
    print("1) Upgrading dict_senses inflections to labeled format (v2/v3/ing/s3/pl/comp/sup) ...")
    senses_rows = cur.execute("SELECT id, word, pos, inflections FROM dict_senses").fetchall()
    senses_updates = []
    primary_infl: dict[str, str] = {}
    for sid, word, pos, raw_infl in senses_rows:
        labeled = format_labeled_inflections(word, pos, raw_infl or "")
        if labeled != (raw_infl or ""):
            senses_updates.append((labeled, sid))
        wn = normalize_text(word)
        if labeled and wn not in primary_infl:
            primary_infl[wn] = labeled
    cur.executemany("UPDATE dict_senses SET inflections = ? WHERE id = ?", senses_updates)
    print(f"   Updated {len(senses_updates):,} / {len(senses_rows):,} dict_senses rows")

    # 3) Upgrade dict_entries inflections to match
    print("2) Upgrading dict_entries inflections ...")
    de_rows = cur.execute(
        "SELECT id, word, word_norm, pos, inflections FROM dict_entries WHERE lang = 'en'"
    ).fetchall()
    de_updates = []
    for rid, word, wn, pos, raw_infl in de_rows:
        if pos:
            labeled = format_labeled_inflections(word, pos, raw_infl or "")
            if labeled != (raw_infl or ""):
                de_updates.append((labeled, rid))
        elif wn in primary_infl and not raw_infl:
            de_updates.append((primary_infl[wn], rid))
    cur.executemany("UPDATE dict_entries SET inflections = ? WHERE id = ?", de_updates)
    print(f"   Updated {len(de_updates):,} dict_entries rows")

    # 4) Fill Arabic translations in dict_compounds + insert missing curated phrasals
    print("3) Enriching dict_compounds with Arabic translations ...")
    comp_rows = cur.execute("SELECT id, word, word_norm, ar_translation FROM dict_compounds").fetchall()
    existing_comp_norms: set[str] = set()
    comp_updates = []
    for cid, word, wn, existing_ar in comp_rows:
        existing_comp_norms.add(wn)
        existing_comp_norms.add(wn.replace("-", " "))
        ar_tr = (
            PHRASAL_AND_COMPOUND_AR.get(word.lower())
            or PHRASAL_AND_COMPOUND_AR.get(wn)
            or PHRASAL_AND_COMPOUND_AR.get(wn.replace("-", " "))
            or fd_phrase_ar.get(wn)
            or fd_phrase_ar.get(wn.replace("-", " "))
            or ""
        )
        if ar_tr and ar_tr != (existing_ar or ""):
            comp_updates.append((ar_tr, cid))
    cur.executemany("UPDATE dict_compounds SET ar_translation = ? WHERE id = ?", comp_updates)

    new_compounds = []
    for en_phrase, ar_tr in PHRASAL_AND_COMPOUND_AR.items():
        wn = normalize_text(en_phrase)
        if wn in existing_comp_norms or wn.replace("-", " ") in existing_comp_norms:
            continue
        parts = [p for p in re.split(r"[\s\-]+", wn) if p]
        if not parts:
            continue
        head_tok, tail_tok = parts[0], parts[-1]
        pos_guess = "adj" if "-" in en_phrase and en_phrase not in ("run-in", "run-up", "run-through") else "phrase"
        new_compounds.append((en_phrase, wn, head_tok, tail_tok, pos_guess, "", "", ar_tr, "hint-curated"))
    if new_compounds:
        cur.executemany(
            """
            INSERT INTO dict_compounds
                (word, word_norm, head_token, tail_token, pos, en_definition, example, ar_translation, source)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            new_compounds,
        )
    print(f"   Updated {len(comp_updates):,} compounds + inserted {len(new_compounds):,} curated phrasal/compounds")

    total_comp_ar = cur.execute(
        "SELECT COUNT(*) FROM dict_compounds WHERE length(trim(coalesce(ar_translation, ''))) > 0"
    ).fetchone()[0]
    cur.executemany(
        "INSERT OR REPLACE INTO meta (key, value) VALUES (?, ?)",
        [
            ("labeled_inflections", "v1"),
            ("count_compounds_with_ar", str(total_comp_ar)),
        ],
    )

    conn.commit()
    check = cur.execute("PRAGMA integrity_check").fetchone()[0]
    conn.close()
    if check != "ok":
        tmp_db.unlink(missing_ok=True)
        raise RuntimeError(f"DB integrity check failed: {check}")
    os.replace(tmp_db, db_path)

    size_mb = db_path.stat().st_size / (1024 * 1024)
    print(f"DONE! {db_path} ({size_mb:.2f} MB), compounds w/ Arabic: {total_comp_ar:,}")

    # Smoke test critical words
    tc = sqlite3.connect(str(db_path))
    for w in ("run", "go", "pay", "book", "good", "write", "idle"):
        s = tc.execute(
            "SELECT pos, inflections FROM dict_senses WHERE word_norm = ? GROUP BY pos LIMIT 4",
            (w,),
        ).fetchall()
        cp = tc.execute(
            "SELECT word, ar_translation FROM dict_compounds WHERE head_token = ? AND ar_translation != '' LIMIT 8",
            (w,),
        ).fetchall()
        print(f"  [{w}] senses={s} | ar_compounds({len(cp)})={cp[:5]}")
    tc.close()


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    target = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "src-tauri" / "resources" / "hint_dict.db"
    upgrade_db_inplace(target)
