# وثيقة متطلبات المنتج والهندسة التقنية (Complete PRD & Technical Spec)
## اسم المشروع: **Hint** — المترجم الفوري، القاموس الشامل، ومساعد الكتابة الذكي (100% Offline)

---

## 1. نظرة عامة على المنتج (Product Overview)
**Hint** هو تطبيق سطح مكتب فائق الخفة والسرعة لنظام **Windows**، يعمل **بدون إنترنت بالكامل (100% Offline)**، ويجمع أربع قدرات أساسية في تجربة واحدة سلسة:
1. **الترجمة الفورية والـ OCR على الشاشة:** ترجمة الكلمات، الجمل، وواجهات البرامج عبر اختصارات قابلة للتخصيص (مثل `Alt + Click`) وتحديد مناطق الشاشة، مع النطق الصوتي.
2. **القاموس الغني ومتعلقات الكلمة والاختصارات (VerbAce-Style + Acronyms):** عرض المعاني مقسمة حسب نوع الكلمة، النطق الصوتي، التصريفات، التعريف الإنجليزي، المطابقات الجزئية والعبارات المرتبطة (Collocations & Idioms)، بالإضافة إلى فك رموز الاختصارات في جميع المجالات (برمجية، طبية، سياسية، وعامة).
3. **مترجم النصوص والملفات والصور (Two-Pane & Document Translator):** واجهة بمربعين (عربي ↔ إنجليزي) تدعم السحب والإفلات واللصق المباشر للنصوص والصور والملفات (`PDF`, `DOCX`, `PPTX`, `MD`, `TXT`) مع معاينة مزدوجة وتصدير يحافظ على التنسيق أو بصيغة ثنائية اللغة.
4. **مساعد الكتابة الذكي على مستوى النظام (System-Wide Predictive Typing):** اقتراح الكلمات (عربي/إنجليزي) أثناء الكتابة في أي برنامج، فصل الكلمات الملتصقة بدون مسافات، مع تحكم حسب البرامج ووضع ذكي للتعرف على الأكواد البرمجية.

---

## 2. البنية التقنية (Tech Stack & Architecture)
تم اختيار هذه البنية لتحقيق أعلى سرعة استجابة وأصغر حجم ممكن للملف التنفيذي وملف التثبيت:

* **إطار العمل:** `Tauri v2` (يستخدم WebView2 المدمج في ويندوز بدون تضمين متصفح ثقيل).
* **النواة والواجهة الخلفية (Backend):** لغة `Rust` (تتعامل مع محركات الترجمة `ONNX`/`GGUF`، الـ OCR، الـ TTS، خطاف لوحة المفاتيح، معالجة الملفات، وواجهات ويندوز عبر `windows-rs`).
* **الواجهة الأمامية (Frontend):** `React 18+` + `TypeScript` + `Vite` + `Tailwind CSS` + `lucide-react`.
* **قاعدة البيانات المحلية:** `SQLite` (عبر `rusqlite` مع تفعيل `FTS5` للبحث الفوري في القاموس، المتعلقات، الاختصارات، السجل، والذاكرة المؤقتة).
* **محرك اقتراح الكلمات:** بنية بيانات `FST` / `Trie` مضغوطة في Rust (`fst` crate) لسرعة بحث أقل من `1ms`.

---

## 3. المتطلبات الوظيفية التفصيلية (Functional Requirements)

### أولاً: نظام النماذج المتدرّج ومشاركتها أوفلاين (Multi-Tier Engine & Portable Packs)
1. **تدرّج النماذج المحلية (Tiered Offline NMT):**
   يدعم التطبيق إدارة عدة نماذج محلية والتبديل التلقائي بينها حسب أقوى نموذج متوفر على جهاز المستخدم:
   * **Eco (الخفيف):** `OPUS-MT / MarianMT (en-ar / ar-en)` بصيغة `ONNX INT8` (~50–100 MB) — مخصص للسرعة القصوى والترجمة الفورية (`Alt + Click`).
   * **Balanced (المتوازن):** `NLLB-200-distilled-600M` مضغوط (~350–600 MB) — فهم سياقي ممتاز للجمل والملفات اليومية.
   * **Pro (الدقيق/السياقي):** `M2M-100 (1.2B)` أو نموذج لغوي مضغوط (`Qwen 2.5 / Gemma 3 Quantized Q4`, ~0.9–1.8 GB) — لترجمة الأوراق العلمية والفقرات المعقدة حسب المعنى الدقيق.
   * **Cloud Optional (احتياطي اختياري):** دعم API خارجي (مثل Gemini/OpenAI بمفتاح المستخدم) عند توفر الإنترنت ورغبة المستخدم.
2. **التوجيه الذكي (Smart Routing):**
   * عند استخدام اختصارات الالتقاط السريع (`Alt + Click`)، يختار المحرك أسرع نموذج متاح.
   * عند ترجمة فقرات طويلة أو ملفات كاملة، يختار تلقائياً أقوى نموذج محمّل لدى المستخدم.
3. **مشاركة النماذج أوفلاين بدون تعقيد (Portable Model Packs):**
   * تخزين جميع النماذج في مجلد واضح وموحد (`Hint/models/`) مع ملف تعريف `manifest.json`.
   * توفير زر **"تصدير حزمة النموذج" (Export `.hintmodel`)** وزر **"استيراد من جهازك" (Import `.hintmodel` / Drag & Drop)** لتمكين المستخدمين من مشاركة النماذج مع أصدقائهم عبر الفلاش أو الشبكة المحلية وتشغيلها فوراً بدون إنترنت.

### ثانياً: القاموس الغني، متعلقات الكلمة، والاختصارات (VerbAce-Style Dictionary & Acronyms)
1. **عرض متكامل للقاموس (Rich Word Lookup):**
   عند البحث عن كلمة مفردة (مثل `idle`) يعرض **Hint** بطاقة منظمة تحتوي على:
   * **المطابقات الدقيقة (Exact Matches):** مقسمة حسب نوع الكلمة (`[adj]`, `[v]`, `[n]`)، مع **النطق الصوتي المكتوب (Phonetics)**، **التصريفات والصيغ (Inflections)** مثل `(idler, idlest)`، **التعريف باللغة الإنجليزية**، و**المعاني العربية الدقيقة**.
   * **متعلقات الكلمة والمطابقات الجزئية (Partial Matches & Related Terms):** عرض العبارات المركبة، الأمثال، والمشتقات المرتبطة بالكلمة (مثل `idle talk` ← *كلام فارغ*، و `idler` ← *متسكع، المضيع للوقت*).
2. **محرك التعرف على الاختصارات الشامل (Multi-Domain Acronym Resolver):**
   * قاعدة بيانات مدمجة في SQLite تتعرف تلقائياً على الاختصارات (سواء كُتبت بحروف كبيرة أو صغيرة) وتعرض: **الاسم الكامل بالإنجليزية + المجال/التصنيف + المعنى بالعربية**.
   * يشمل المجالات التالية:
     * **برمجية وتقنية:** `API`, `CLI`, `REST`, `ORM`, `DRY`, `CI/CD`, `DOM`, `SDK`...
     * **طبية وصحية:** `MRI`, `ICU`, `BPM`, `ECG`, `CPR`, `WHO`...
     * **سياسية ومنظمات:** `UN`, `NATO`, `EU`, `GDP`, `IMF`, `NGO`...
     * **عامة ويومية:** `ASAP`, `BTW`, `FYI`, `TBD`, `ETA`, `FAQ`, `DIY`...
   * في حال وجود أكثر من معنى لنفس الاختصار (مثلاً `AI` أو `OS` أو `PR`)، يعرض جميع المعاني مصنفة حسب المجال بوضوح.

### ثالثاً: الالتقاط الفوري، الـ OCR، النطق، وتخصيص الاختصارات
1. **الترجمة الفورية والنافذة العائمة:**
   * التقاط النص المحدد من أي برنامج عبر `Windows UI Automation` (مع بديل الحافظة المؤقت مع استعادة محتواها الأصلي).
   * عرض نافذة منبثقة عائمة (`TranslationPopup`) بجانب الماوس تعرض الترجمة، متعلقات الكلمة أو فك الاختصار، زر النطق، وزر الحفظ دون سرقة التركيز (`focus: false`).
2. **الـ OCR والنطق الصوتي (Zero-Bloat Native APIs):**
   * طبقة تحديد منطقة على الشاشة (`RegionCapture`) لاستخراج النص وترجمته عبر محرك **Windows Native OCR** (`Windows.Media.Ocr`).
   * نطق الكلمات والجمل أوفلاين عبر **Windows Native TTS** (`Windows.Media.SpeechSynthesis`).
3. **تخصيص كامل للاختصارات (Customizable Hotkeys):**
   * شاشة إعدادات مخصصة لتغيير أي اختصار (ترجمة فورية، OCR، فتح النافذة، تفعيل/تعطيل الاقتراحات).
   * فحص تلقائي لتعارض الاختصارات، مع زر **"استعادة الافتراضي" (Reset to Default)** لكل اختصار أو للكل دفعة واحدة.

### رابعاً: مترجم النصوص والملفات والصور (Two-Pane & Document Translator)
1. **واجهة المربعين (Two-Pane UI):**
   * مربعان متجاوران (عربي ↔ إنجليزي) مع تعرف تلقائي على اللغة، ودعم كامل لـ **السحب والإفلات (Drag & Drop)** و**اللصق المباشر (`Ctrl + V`)** للنصوص، الصور (`PNG/JPG/WebP`)، والملفات (`TXT`, `MD`, `DOCX`, `PPTX`, `PDF`).
2. **استراتيجية ترجمة الملفات والـ PDF المزدوجة:**
   * **للملفات النصية والـ Office (`MD`, `DOCX`, `PPTX`):** ترجمة المحتوى داخل بنية XML/Markdown مع الحفاظ على التنسيق وعكس الاتجاه إلى `RTL` للعربية، أو توليد نسخة بصفحة/شريحة أصلية تليها مترجمة.
   * **استراتيجية الـ PDF المزدوجة (Dual PDF Strategy):**
     1. **المعاينة الحية جنباً إلى جنب (Side-by-Side Viewer):** عرض الصفحة الأصلية على اليسار والترجمة المنسقة على اليمين مع تزامن التمرير (Synced Scroll).
     2. **التصدير المزدوج (Dual Export):** إمكانية التصدير كـ **ملف ثنائي اللغة** (صفحة أصلية تليها صفحة مترجمة بنفس الترتيب) أو **ملف مترجم فقط** بصيغة `MD` / `DOCX` / `PDF` نظيف يدعم الخط العربي والـ RTL بشكل سليم.
3. **حماية الأكواد والمعجم الشخصي (Code Shield & Custom Glossary):**
   * حماية تلقائية لكتل الأكواد (`` `code` `` و ```` ``` ````) والمتغيرات والروابط من الترجمة.
   * جدول **معجم شخصي (Custom Glossary)** يحدد فيه المستخدم مصطلحات تُترك كما هي أو تُترجم بمقابل محدد.

### خامساً: الذاكرة المحلية وسجل الترجمة (History & Instant Cache)
* حفظ جميع الكلمات والجمل المترجمة في SQLite مع التاريخ والمصدر، وإمكانية البحث فيها وتصنيفها كـ **مفضلة (Favorites)**.
* **ذاكرة تخزين مؤقت فورية (Translation Cache):** عند إعادة ترجمة كلمة أو جملة سبق ترجمتها، تُعرض النتيجة فوراً من قاعدة البيانات (`< 2ms`) بدون استهلاك المعالج.

### سادساً: مساعد الكتابة الذكي على مستوى النظام (System-Wide Predictive Typing)
1. **اقتراح الكلمات أثناء الكتابة:** مراقبة الكتابة عبر `WH_KEYBOARD_LL` وإظهار شريط اقتراحات عائم (`SuggestionBar`) بجوار مؤشر الكتابة (`Caret Position`) بعد حرفين أو ثلاثة (عربي/إنجليزي)، مع الإكمال عبر `Tab` أو `1-3` أو الماوس.
2. **فصل الكلمات الملتصقة (Smart Word Segmentation):** خوارزمية خفيفة (`Trie + DP`) تفصل الكلمات المكتوبة بدون مسافة (مثل: `كيفحالك` ← `كيف حالك`، و `helloworld` ← `hello world`).
3. **التحكم حسب التطبيق (App-Specific Rules):** قراءة العملية النشطة (`GetForegroundWindow`) وتطبيق قوائم السماح أو الحظر (`Allow / Block`).
4. **وضع التعرف على الأكواد (Code-Aware Mode):** اكتشاف تلقائي لبيئات البرمجة (`code.exe`, `devenv.exe`, `WindowsTerminal.exe`) أو أنماط الكود (`camelCase`, `snake_case`, `{ }`) مع خيارين للمستخدم: **إيقاف مؤقت تلقائي (Auto-Pause)** أو **وضع اقتراح الأكواد (Code Keywords Mode)**.

---

## 4. هيكل المشروع المقترح (Project Directory Structure)
```text
hint-app/
├── src/                          # واجهة React + TypeScript
│   ├── components/
│   │   ├── MainWindow/
│   │   │   ├── TranslatorPane.tsx    # واجهة المربعين + Drag & Drop + Paste
│   │   │   ├── DictionaryView.tsx    # عرض VerbAce (معاني، متعلقات، اختصارات)
│   │   │   ├── PdfSideBySide.tsx     # معاينة الـ PDF جنباً إلى جنب
│   │   │   ├── HistoryView.tsx       # السجل والمفضلة
│   │   │   ├── ModelManager.tsx      # إدارة النماذج وتصدير/استيراد .hintmodel
│   │   │   └── SettingsView.tsx      # الاختصارات، قواعد البرامج، المعجم الشخصي
│   │   ├── TranslationPopup.tsx      # النافذة العائمة للترجمة الفورية
│   │   ├── SuggestionBar.tsx         # شريط اقتراح الكلمات العائم
│   │   └── RegionCapture.tsx         # طبقة تحديد منطقة الشاشة للـ OCR
│   ├── hooks/                        # Tauri IPC Hooks
│   ├── store/                        # إدارة الحالة (Zustand)
│   └── App.tsx
├── src-tauri/                    # نواة Rust + Tauri v2
│   ├── src/
│   │   ├── main.rs                   # تهيئة النوافذ، System Tray، والاختصارات
│   │   ├── commands.rs               # أوامر Tauri IPC
│   │   ├── translator/               # Multi-Tier Engine (ort/GGUF) + Smart Router + Code Shield
│   │   ├── documents/                # معالجة PDF, DOCX, PPTX, MD, TXT والتصدير المزدوج
│   │   ├── dictionary/               # محرك القاموس الغني، المتعلقات، وفك الاختصارات
│   │   ├── models/                   # إدارة النماذج + تصدير واستيراد .hintmodel
│   │   ├── ocr/                      # Windows Native OCR + Screen Capture
│   │   ├── tts/                      # Windows Native TTS
│   │   ├── typing/                   # WH_KEYBOARD_LL + Caret + Segmentation + Code-Aware
│   │   ├── db/                       # SQLite + FTS5 + Cache + Glossary + Rules
│   │   └── window_mgr.rs             # إدارة النوافذ العائمة بدون سرقة التركيز
│   ├── resources/                    # قواعد بيانات القاموس والاختصارات المضغوطة
│   ├── Cargo.toml
│   └── tauri.conf.json
├── package.json
└── vite.config.ts
```

---

## 5. مخطط قاعدة البيانات المحلية (SQLite Schema)
```sql
-- 1. القاموس الغني (VerbAce-Style: مطابقات دقيقة، تصريفات، نطق، تعريفات)
CREATE VIRTUAL TABLE dictionary_fts USING fts5(
    word, phonetics, inflections, pos, en_definition, ar_translation, is_phrase
);

-- 2. قاموس الاختصارات متعدد المجالات (برمجية، طبية، سياسية، عامة)
CREATE VIRTUAL TABLE acronyms_fts USING fts5(
    acronym, full_form, domain, ar_meaning, description
);

-- 3. سجل الترجمة والذاكرة المؤقتة الفورية (History & Cache)
CREATE TABLE translation_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    source_hash TEXT NOT NULL,
    source_text TEXT NOT NULL,
    translated_text TEXT NOT NULL,
    source_lang TEXT NOT NULL,
    target_lang TEXT NOT NULL,
    source_type TEXT NOT NULL, -- 'popup', 'pane', 'ocr', 'doc'
    is_favorite BOOLEAN DEFAULT 0,
    created_at DATETIME DEFAULT CURRENT_TIMESTAMP
);
CREATE INDEX idx_history_hash ON translation_history(source_hash, target_lang);

-- 4. المعجم الشخصي (Custom Glossary)
CREATE TABLE custom_glossary (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    term TEXT UNIQUE NOT NULL,
    preferred_translation TEXT NOT NULL, -- أو نفس الكلمة لمنع ترجمتها
    case_sensitive BOOLEAN DEFAULT 0
);

-- 5. قواعد البرامج لمساعد الكتابة
CREATE TABLE app_rules (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    process_name TEXT UNIQUE NOT NULL, -- e.g., "code.exe"
    mode TEXT NOT NULL CHECK(mode IN ('allow', 'block', 'code_only'))
);

-- 6. الاختصارات القابلة للتخصيص
CREATE TABLE keybindings (
    action_id TEXT PRIMARY KEY, -- 'instant_translate', 'ocr_capture', 'toggle_typing'
    shortcut TEXT NOT NULL,
    default_shortcut TEXT NOT NULL
);
```

---

## 6. توجيهات صارمة للذكاء الاصطناعي المبرمج (AI Coding Directives - Size & Packaging)
> **تعليمات إلزامية للمبرمج (AI Agent):** يجب الالتزام التام بهذه القواعد لضمان إنتاج **أصغر حجم ممكن للمشروع وملف التثبيت** مع أعلى أداء:

1. **إعدادات ضغط Rust (`src-tauri/Cargo.toml`):**
   ```toml
   [profile.release]
   panic = "abort"     # إزالة كود تتبع الأخطاء لتقليص الحجم
   codegen-units = 1   # تحسين التحويل البرمجي وتقليص الحجم
   lto = true          # تفعيل Link-Time Optimization
   opt-level = "z"     # التحسين لأصغر حجم ممكن للملف التنفيذي
   strip = true        # إزالة رموز التصحيح (Debug Symbols)
   ```
2. **واجهات النظام الأصلية (Zero-Bloat Native APIs):**
   * **ممنوع** تضمين Tesseract OCR أو Python Runtime أو Electron.
   * الاعتماد الكلي على `windows-rs` للوصول إلى `Windows.Media.Ocr`، `Windows.Media.SpeechSynthesis`، `WH_KEYBOARD_LL`، و`UI Automation`.
3. **نظام البناء المزدوج لملف التثبيت (Dual Setup Packaging):**
   * إعداد سكربت بناء (NSIS مع ضغط `LZMA Solid Compression`) ينتج نسختين:
     1. **`Hint-Lite-Setup.exe` (< 15 MB):** التطبيق الأساسي + القاموس والاختصارات المضغوطة (بدون نماذج الترجمة العصبية، مع إمكانية تحميلها أو استيرادها لاحقاً).
     2. **`Hint-Full-Offline-Setup.exe`:** مدمج معه النموذج الخفيف/المتوازن جاهز للعمل أوفلاين من أول لحظة بعد التثبيت.
4. **كفاءة الذاكرة والأداء (Memory & UI Efficiency):**
   * تحميل نماذج الترجمة بشكل كسول (Lazy Loading) مع تفريغ تلقائي بعد فترة خمول لإبقاء استهلاك الرام في الخلفية أقل من **35–50 MB**.
   * النوافذ العائمة (`TranslationPopup` و `SuggestionBar`) يجب أن تكون `decorations: false`، `transparent: true`، `alwaysOnTop: true`، ولا تسرق التركيز (`focus: false`).
   * في `vite.config.ts`: تعطيل `sourcemap` وتفعيل `minify: 'esbuild'` وتجنب المكتبات الثقيلة.

---

## 7. خطة التنفيذ المرحلية (Development Roadmap)
* **المرحلة 1 (الأساس والهوية):** تهيئة مشروع `Hint` بـ Tauri v2 + React + Rust، إعداد System Tray، نظام الاختصارات القابلة للتخصيص، والنوافذ العائمة بدون سرقة التركيز.
* **المرحلة 2 (القاموس والاختصارات والـ OCR):** بناء قاعدة بيانات SQLite (القاموس الغني بأسلوب VerbAce + متعلقات الكلمة + قاموس الاختصارات متعدد المجالات)، ودمج Windows Native OCR وTTS.
* **المرحلة 3 (محرك الترجمة المتدرّج ومشاركة النماذج):** دمج `ort` + Smart Router + Cache + ميزة تصدير واستيراد حزم `.hintmodel`.
* **المرحلة 4 (مترجم النصوص والملفات):** بناء واجهة المربعين (Drag & Drop + Paste)، دعم `DOCX/PPTX/MD/TXT`، واستراتيجية الـ PDF المزدوجة (Side-by-Side + Dual Export) مع Code Shield.
* **المرحلة 5 (مساعد الكتابة الذكي):** بناء `WH_KEYBOARD_LL` + تتبع مؤشر الكتابة + محرك اقتراح الكلمات (`fst`) + فصل الكلمات الملتصقة + App Rules وCode-Aware Mode.
* **المرحلة 6 (التغليف المزدوج):** تطبيق أوامر تقليص الحجم وإصدار نسختي `Hint-Lite-Setup.exe` و `Hint-Full-Offline-Setup.exe`.