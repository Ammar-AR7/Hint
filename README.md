<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="96" height="96" alt="Hint Logo" />
</p>

# Hint — المترجم الفوري، القاموس الشامل، ومساعد الكتابة الذكي (100% Offline)

**Hint** هو تطبيق سطح مكتب فائق الخفة والسرعة لنظام **Windows**، يعمل **دون إنترنت بالكامل (100% Offline)**، ومبني بـ **Tauri v2 + Rust + React + TypeScript + Tailwind CSS**.

---

## لقطات من داخل التطبيق (Screenshots)

سيتم تحديث لقطات الشاشة بعد المعاينة بالهوية الفيروزية والتباين الجديد (`المترجم الفوري`، `القاموس والاختصارات`، `إدارة النماذج`، و`الإعدادات وتخصيص الخطوط`).

---

## المزايا الرئيسية (Features)

1. **الترجمة الفورية والـ OCR على الشاشة:**
   - نافذة عائمة (`TranslationPopup`) بجانب الماوس لا تسرق التركيز (`focus: false`).
   - التقاط مناطق الشاشة (`RegionCapture`) عبر **Windows Native OCR** (`Windows.Media.Ocr`).
   - النطق الصوتي أوفلاين عبر **Windows Native TTS** (`Windows.Media.SpeechSynthesis`).
2. **القاموس الغني والاختصارات (`VerbAce-Style + Multi-Domain Acronyms`):**
   - مطابقات دقيقة مقسمة حسب نوع الكلمة (`[adj]`, `[v]`, `[n]`) مع النطق الصوتي، التصريفات، والتعريف الإنجليزي.
   - متعلقات الكلمة والعبارات المرتبطة.
   - فك رموز الاختصارات في المجالات البرمجية، الطبية، السياسية، والعامة (بما فيها الاختصارات متعددة المعاني مثل `AI`, `OS`, `PR`).
3. **مترجم النصوص والملفات والصور (`Two-Pane & Document Translator`):**
   - سحب وإفلات ولصق مباشر للنصوص والصور والملفات (`TXT`, `MD`, `DOCX`, `PPTX`, `PDF`).
   - معاينة `PDF` مزدوجة (`Side-by-Side`) مع تمرير متزامن (`Synced Scroll`) وتصدير مزدوج أو مترجم فقط (`RTL`).
   - حماية تلقائية لكتل الأكواد (`Code Shield`) ومعجم شخصي (`Custom Glossary`).
4. **مساعد الكتابة الذكي (`System-Wide Predictive Typing`):**
   - شريط اقتراحات عائم (`SuggestionBar`)، فصل الكلمات الملتصقة (`كيفحالك ← كيف حالك`)، قواعد حسب البرامج (`Allow / Block / Code Only`)، ووضع `Code-Aware`.
5. **نظام النماذج المتدرّج (`Multi-Tier Smart Routing` + `.hintmodel`):**
   - **`mozilla` (الأساسي):** Mozilla Firefox Translations (`Bergamot base-memory en↔ar`, **48.5 MB** فقط).
   - **`eco`:** OPUS-MT / MarianMT (`ONNX INT8`, ~477 MB).
   - **`balanced`:** NLLB-200-distilled-600M (`ONNX Quantized`, ~874 MB).
   - **`pro`:** Tencent `HY-MT1.5-1.8B` (`Q3_K_M GGUF`, ~907 MB).
   - **`cloud`:** اختياري بمفتاح API المستخدم فقط.
   - استيراد وتصدير حزم `.hintmodel` للمشاركة أوفلاين بدون إنترنت.

---

## متطلبات البناء (Prerequisites)

- **Node.js 20+**
- **Rust (stable)** مع هدف `x86_64-pc-windows-msvc`
- **Tauri v2 CLI** (مضمّن في `devDependencies`)

## التشغيل والتطوير (Development)

```powershell
# تثبيت التبعيات
npm install

# فحص الأنواع وبناء الواجهة
npx tsc --noEmit
npm run build

# فحص نواة Rust
cd src-tauri
cargo check

# تشغيل التطبيق
cd ..
npm run tauri dev
```

## بناء نسختي التثبيت (Dual Setup Installers)

```powershell
# نسخة Lite الخفيفة (بدون نماذج لغوية)
powershell -ExecutionPolicy Bypass -File scripts/build-installers.ps1 -Variant lite

# نسخة Full Offline (مدمج معها نموذج Mozilla Bergamot الأساسي ~48.5 MB)
powershell -ExecutionPolicy Bypass -File scripts/build-installers.ps1 -Variant full

# بناء النسختين معاً
powershell -ExecutionPolicy Bypass -File scripts/build-installers.ps1 -Variant both
```

## الخطط المستقبلية (Roadmap)

اطّلع على [ROADMAP_FUTURE.md](ROADMAP_FUTURE.md) لتفاصيل الميزات القادمة (مثل الترجمة الحية لواجهات الألعاب والبرامج `Live Game & UI Overlay` بأمان كامل ضد الـ Anti-Cheat).

## الرخصة (License)

هذا المشروع مفتوح المصدر تحت رخصة [MIT](LICENSE).
