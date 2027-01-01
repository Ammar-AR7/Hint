import { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import type {
  AcronymEntry,
  AppRule,
  DictionaryEntry,
  DictionaryFilter,
  DictionaryMatchItem,
  DictionarySearchResponse,
  DocumentExportFormat,
  GlossaryEntry,
  HistoryItem,
  Keybinding,
  ModelTierInfo,
  ShortcutAction,
  SuggestionItem,
  TranslationRequest,
  TranslationResult,
  TypingDiagnostics,
} from '@/types';

export function isTauriRuntime(): boolean {
  return (
    typeof window !== 'undefined' &&
    ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
  );
}

// ---------------------------------------------------------------------------
// Rich offline mock data for browser preview / fallback when outside Tauri
// ---------------------------------------------------------------------------

const MOCK_DICTIONARY: Record<string, DictionaryEntry> = {
  idle: {
    word: 'idle',
    phonetic: '/ˈaɪ.dəl/',
    inflections: ['idled', 'idling', 'idler', 'idlest'],
    exactSenses: [
      {
        pos: 'adj',
        enDefinition: 'Not active or in use; spending time doing nothing.',
        arTranslation: 'خامل، عاطل، غير نشط، في وضع السكون',
        exampleEn: 'The engine was left idle while we waited.',
        exampleAr: 'تُرك المحرك في وضع السكون بينما كنا ننتظر.',
      },
      {
        pos: 'v',
        enDefinition: 'Run slowly while disconnected from a load; spend time lazily.',
        arTranslation: 'يعمل في وضع الخمول، يتكاسل، يضيّع الوقت',
        exampleEn: 'The server idles at 2% CPU overnight.',
        exampleAr: 'يعمل الخادم في وضع الخمول عند 2% من المعالج ليلاً.',
      },
      {
        pos: 'n',
        enDefinition: 'A state of inactivity or low-power operation.',
        arTranslation: 'حالة الخمول، وضع السكون',
      },
    ],
    partialMatches: [
      { term: 'idle time', pos: 'n', arTranslation: 'وقت الخمول / فترة التوقف' },
      { term: 'idle thread', pos: 'n', arTranslation: 'خيط المعالجة الخامل' },
      { term: 'idly', pos: 'adv', arTranslation: 'بلا هدف، بتكاسل' },
    ],
    collocations: [
      { phrase: 'stand idle', arTranslation: 'يبقى بلا عمل / متوقفاً' },
      { phrase: 'idle capacity', arTranslation: 'طاقة غير مستغلة' },
      { phrase: 'idle curiosity', arTranslation: 'فضول عابر' },
    ],
  },
  run: {
    word: 'run',
    phonetic: '/rʌn/',
    inflections: ['ran', 'running', 'runs'],
    exactSenses: [
      {
        pos: 'v',
        enDefinition: 'Move at a speed faster than a walk; operate or execute a program.',
        arTranslation: 'يركض، يجري، يشغّل برنامجاً، يدير',
        exampleEn: 'Run the build script before committing.',
        exampleAr: 'شغّل نص البناء قبل حفظ التغييرات.',
      },
      {
        pos: 'n',
        enDefinition: 'An act of running; a single execution cycle of software.',
        arTranslation: 'جولة تشغيل، ركض، مسار',
      },
    ],
    partialMatches: [
      { term: 'runtime', pos: 'n', arTranslation: 'وقت التشغيل' },
      { term: 'runner', pos: 'n', arTranslation: 'عدّاء / منفّذ المهام' },
    ],
    collocations: [
      { phrase: 'run locally', arTranslation: 'يعمل محلياً' },
      { phrase: 'in the long run', arTranslation: 'على المدى الطويل' },
      { phrase: 'run out of memory', arTranslation: 'نفاد الذاكرة' },
    ],
  },
  hint: {
    word: 'hint',
    phonetic: '/hɪnt/',
    inflections: ['hints', 'hinted', 'hinting'],
    exactSenses: [
      {
        pos: 'n',
        enDefinition: 'A slight or indirect indication or suggestion; a helpful tip.',
        arTranslation: 'تلميح، إشارة، نصيحة سريعة',
        exampleEn: 'Hint offers instant word suggestions as you type.',
        exampleAr: 'يقدّم Hint اقتراحات فورية للكلمات أثناء الكتابة.',
      },
      {
        pos: 'v',
        enDefinition: 'Suggest or indicate something indirectly.',
        arTranslation: 'يلمّح إلى، يشير بشكل غير مباشر',
      },
    ],
    partialMatches: [{ term: 'type hint', pos: 'n', arTranslation: 'تلميح نوع البيانات' }],
    collocations: [
      { phrase: 'take a hint', arTranslation: 'يفهم التلميح' },
      { phrase: 'helpful hint', arTranslation: 'تلميح مفيد' },
    ],
  },
  translate: {
    word: 'translate',
    phonetic: '/trænsˈleɪt/',
    inflections: ['translates', 'translated', 'translating', 'translation'],
    exactSenses: [
      {
        pos: 'v',
        enDefinition: 'Express the sense of words or text in another language.',
        arTranslation: 'يترجم، ينقل المعنى إلى لغة أخرى',
      },
      {
        pos: 'v',
        enDefinition: 'Convert something into a different form or medium.',
        arTranslation: 'يحوّل إلى صيغة أخرى، يترجم عملياً',
      },
    ],
    partialMatches: [
      { term: 'translator', pos: 'n', arTranslation: 'مترجم' },
      { term: 'translation memory', pos: 'n', arTranslation: 'ذاكرة الترجمة' },
    ],
    collocations: [
      { phrase: 'translate accurately', arTranslation: 'يترجم بدقة' },
      { phrase: 'lost in translation', arTranslation: 'ضاع المعنى في الترجمة' },
    ],
  },
};

const MOCK_ACRONYMS: Record<string, AcronymEntry> = {
  AI: {
    acronym: 'AI',
    meanings: [
      {
        domain: 'Technology',
        domainAr: 'تقنية ومعلوماتية',
        fullForm: 'Artificial Intelligence',
        arTranslation: 'الذكاء الاصطناعي',
        descriptionAr: 'تطوير أنظمة قادرة على أداء مهام تتطلب فهماً بشرياً.',
      },
      {
        domain: 'Medicine',
        domainAr: 'طب',
        fullForm: 'Aortic Insufficiency',
        arTranslation: 'قصور الصمام الأبهري',
      },
      {
        domain: 'Agriculture',
        domainAr: 'زراعة',
        fullForm: 'Artificial Insemination',
        arTranslation: 'التلقيح الاصطناعي',
      },
    ],
  },
  OS: {
    acronym: 'OS',
    meanings: [
      {
        domain: 'Technology',
        domainAr: 'تقنية ومعلوماتية',
        fullForm: 'Operating System',
        arTranslation: 'نظام التشغيل',
        descriptionAr: 'البرنامج الأساسي الذي يدير موارد الحاسب مثل Windows وLinux.',
      },
      {
        domain: 'Medicine',
        domainAr: 'طب',
        fullForm: 'Oculus Sinister',
        arTranslation: 'العين اليسرى',
      },
      {
        domain: 'Business',
        domainAr: 'أعمال',
        fullForm: 'Open Source',
        arTranslation: 'مفتوح المصدر',
      },
    ],
  },
  PR: {
    acronym: 'PR',
    meanings: [
      {
        domain: 'Software',
        domainAr: 'هندسة برمجيات',
        fullForm: 'Pull Request',
        arTranslation: 'طلب دمج تعديلات برمجية',
      },
      {
        domain: 'Business',
        domainAr: 'إعلام وأعمال',
        fullForm: 'Public Relations',
        arTranslation: 'العلاقات العامة',
      },
      {
        domain: 'Sports / Gaming',
        domainAr: 'رياضة',
        fullForm: 'Personal Record',
        arTranslation: 'رقم قياسي شخصي',
      },
    ],
  },
  API: {
    acronym: 'API',
    meanings: [
      {
        domain: 'Software',
        domainAr: 'برمجة',
        fullForm: 'Application Programming Interface',
        arTranslation: 'واجهة برمجة التطبيقات',
      },
    ],
  },
  MRI: {
    acronym: 'MRI',
    meanings: [
      {
        domain: 'Medicine',
        domainAr: 'طب',
        fullForm: 'Magnetic Resonance Imaging',
        arTranslation: 'التصوير بالرنين المغناطيسي',
      },
    ],
  },
  ASAP: {
    acronym: 'ASAP',
    meanings: [
      {
        domain: 'Everyday',
        domainAr: 'عام ويومي',
        fullForm: 'As Soon As Possible',
        arTranslation: 'في أقرب وقت ممكن',
      },
    ],
  },
};

export const MOCK_MODELS: ModelTierInfo[] = [
  {
    id: 'mozilla',
    nameAr: 'Mozilla Bergamot (الأساسي)',
    nameEn: 'Mozilla Bergamot (Primary)',
    subtitleAr: 'نموذج لغوي فائق الخفة والسرعة (base-memory en↔ar, intgemm)',
    subtitleEn: 'Ultra-light fast language model (base-memory en↔ar, intgemm)',
    sizeLabel: '48.5 MB (en↔ar)',
    ramLabel: '256 MB RAM',
    status: 'active',
    recommended: true,
    notesAr: 'الخيار الأساسي للترجمة الفورية (Alt + Click) والاستخدام اليومي الخفيف.',
    notesEn: 'Primary default for instant translation (Alt + Click) and everyday use.',
  },
  {
    id: 'eco',
    nameAr: 'Eco (OPUS-MT ONNX)',
    nameEn: 'Eco (OPUS-MT)',
    subtitleAr: 'نموذج لغوي محلي (en-ar / ar-en) بصيغة ONNX INT8',
    subtitleEn: 'Local OPUS-MT language model (ONNX INT8)',
    sizeLabel: '477 MB (en↔ar)',
    ramLabel: '1 GB RAM',
    status: 'downloaded',
    notesAr: 'بديل محلي متين للمصطلحات والتشكيل.',
    notesEn: 'Solid local alternative for terminology and diacritics.',
  },
  {
    id: 'balanced',
    nameAr: 'Balanced (NLLB-200)',
    nameEn: 'Balanced (NLLB-200)',
    subtitleAr: 'توازن ممتاز بين جودة الترجمة وسرعة المعالجة المحلية (600M)',
    subtitleEn: 'Great balance between translation quality and local speed (600M)',
    sizeLabel: '874 MB (en↔ar)',
    ramLabel: '2 GB RAM',
    status: 'downloaded',
    notesAr: 'يدعم الفصحى واللهجات والملفات متوسطة الحجم.',
    notesEn: 'Handles Modern Standard Arabic, dialects, and medium documents.',
  },
  {
    id: 'pro',
    nameAr: 'Pro (HY-MT1.5-1.8B)',
    nameEn: 'Pro (HY-MT1.5-1.8B)',
    subtitleAr: 'نموذج لغوي متخصص للترجمة الاحترافية (Tencent Q3_K_M GGUF)',
    subtitleEn: 'Dedicated high-accuracy translation model (Tencent Q3_K_M GGUF)',
    sizeLabel: '907 MB',
    ramLabel: '3 GB RAM',
    status: 'not_downloaded',
    notesAr: 'يوفر صياغة عربية أدق مع احتفاظ ممتاز بالمصطلحات العلمية والتقنية.',
    notesEn: 'Sharper Arabic phrasing with strong technical and academic fidelity.',
  },
  {
    id: 'cloud',
    nameAr: 'Cloud Optional (سحابي اختياري)',
    nameEn: 'Cloud Optional',
    subtitleAr: 'اتصال اختياري بمزود خارجي عند تفعيله يدوياً فقط',
    subtitleEn: 'Optional external provider only when manually enabled',
    sizeLabel: '0 MB (API)',
    ramLabel: '—',
    status: 'not_downloaded',
    cloudOptional: true,
    notesAr: 'معطّل افتراضياً للحفاظ على الخصوصية والعمل دون إنترنت.',
    notesEn: 'Disabled by default for privacy and offline-first use.',
  },
];

export const MOCK_HISTORY: HistoryItem[] = [
  {
    id: 1,
    sourceText: 'The server idles at low power overnight.',
    translatedText: 'يعمل الخادم في وضع الخمول بطاقة منخفضة ليلاً.',
    sourceLang: 'en',
    targetLang: 'ar',
    source: 'pane',
    engineUsed: 'dictionary_cache',
    isFavorite: true,
    createdAt: '2026-12-30T08:15:00Z',
  },
  {
    id: 2,
    sourceText: 'API',
    translatedText: 'واجهة برمجة التطبيقات (Application Programming Interface)',
    sourceLang: 'en',
    targetLang: 'ar',
    source: 'popup',
    engineUsed: 'acronym_fts',
    isFavorite: true,
    createdAt: '2026-12-30T07:50:00Z',
  },
  {
    id: 3,
    sourceText: 'Magnetic Resonance Imaging (MRI) results',
    translatedText: 'نتائج التصوير بالرنين المغناطيسي (MRI)',
    sourceLang: 'en',
    targetLang: 'ar',
    source: 'ocr',
    engineUsed: 'windows_ocr',
    isFavorite: false,
    createdAt: '2026-12-29T19:22:00Z',
  },
  {
    id: 4,
    sourceText: 'Privacy Policy — Section 2: Local Processing',
    translatedText: 'سياسة الخصوصية — القسم 2: المعالجة المحلية',
    sourceLang: 'en',
    targetLang: 'ar',
    source: 'doc',
    engineUsed: 'doc_preview',
    isFavorite: false,
    createdAt: '2026-12-29T14:08:00Z',
  },
];

export const MOCK_SUGGESTIONS: SuggestionItem[] = [
  { index: 1, text: 'كيف حالك', kind: 'segmentation', hint: 'كيفحالك' },
  { index: 2, text: 'hello world', kind: 'segmentation', hint: 'helloworld' },
  { index: 3, text: 'translation', kind: 'completion' },
  { index: 4, text: 'الترجمة الفورية', kind: 'bilingual' },
  { index: 5, text: 'function', kind: 'code' },
];

// ---------------------------------------------------------------------------
// IPC wrappers (calls Tauri backend when available, falls back cleanly)
// ---------------------------------------------------------------------------

export async function translateText(req: TranslationRequest): Promise<TranslationResult> {
  if (isTauriRuntime()) {
    try {
      const raw = await invoke<{
        translated_text: string;
        source_lang: string;
        target_lang: string;
        tier_used: string;
        from_cache: boolean;
        from_dictionary: boolean;
        model_installed: boolean;
        protected_tokens: number | string[];
        latency_ms: number;
        notice?: string | null;
      }>('translate_text', {
        req: {
          text: req.text,
          source_lang: req.sourceLang === 'auto' ? undefined : req.sourceLang,
          target_lang: req.targetLang,
          source_type: req.source ?? 'pane',
          tier_override: req.tier,
          use_code_shield: req.codeShield ?? true,
        },
      });
      const shieldCount = Array.isArray(raw.protected_tokens)
        ? raw.protected_tokens.length
        : typeof raw.protected_tokens === 'number'
          ? raw.protected_tokens
          : 0;
      return {
        sourceText: req.text,
        translatedText: raw.translated_text,
        detectedLang: raw.source_lang === 'ar' ? 'ar' : 'en',
        targetLang: raw.target_lang === 'en' ? 'en' : 'ar',
        engineUsed: raw.tier_used,
        cacheHit: raw.from_cache || raw.from_dictionary,
        latencyMs: raw.latency_ms,
        codeShieldCount: shieldCount,
        glossaryMatches: [],
        modelLoaded: raw.model_installed,
        notice: raw.notice ?? undefined,
      };
    } catch (err) {
      console.warn('[Hint IPC] translate_text fallback:', err);
    }
  }

  const trimmed = req.text.trim();
  const hasArabic = /[\u0600-\u06FF]/.test(trimmed);
  const detectedLang: 'ar' | 'en' =
    req.sourceLang === 'auto' ? (hasArabic ? 'ar' : 'en') : req.sourceLang;

  const codeMatches = req.codeShield
    ? trimmed.match(/```[\s\S]*?```|`[^`]+`|https?:\/\/\S+/g) ?? []
    : [];

  const lower = trimmed.toLowerCase();
  const upper = trimmed.toUpperCase();
  if (MOCK_ACRONYMS[upper]) {
    const first = MOCK_ACRONYMS[upper].meanings[0];
    return {
      sourceText: trimmed,
      translatedText:
        req.targetLang === 'ar'
          ? `${first.arTranslation} (${first.fullForm})`
          : first.fullForm,
      detectedLang,
      targetLang: req.targetLang,
      engineUsed: 'acronym_fts',
      cacheHit: true,
      latencyMs: 1.2,
      codeShieldCount: codeMatches.length,
      glossaryMatches: [],
      modelLoaded: false,
    };
  }

  if (MOCK_DICTIONARY[lower]) {
    const first = MOCK_DICTIONARY[lower].exactSenses[0];
    return {
      sourceText: trimmed,
      translatedText:
        req.targetLang === 'ar' ? first.arTranslation : first.enDefinition,
      detectedLang,
      targetLang: req.targetLang,
      engineUsed: 'dictionary_fts',
      cacheHit: true,
      latencyMs: 1.4,
      codeShieldCount: codeMatches.length,
      glossaryMatches: [],
      modelLoaded: false,
    };
  }

  return {
    sourceText: trimmed,
    translatedText:
      req.targetLang === 'ar'
        ? `[وضع القاموس والذاكرة — لا يوجد نموذج لغوي محمّل بعد]\n${trimmed}`
        : `[Dictionary & Cache mode — no language model loaded yet]\n${trimmed}`,
    detectedLang,
    targetLang: req.targetLang,
    engineUsed: 'no_model_fallback',
    cacheHit: false,
    latencyMs: 1.8,
    codeShieldCount: codeMatches.length,
    glossaryMatches: /Hint/i.test(trimmed) ? ['Hint'] : [],
    modelLoaded: false,
    notice:
      req.targetLang === 'ar'
        ? 'لم يتم تحميل نموذج لغوي محلي بعد.'
        : 'No local language model loaded yet.',
  };
}

const DOMAIN_LABELS_AR: Record<string, string> = {
  tech: 'تقنية ومعلوماتية',
  medical: 'طب وصحة',
  politics: 'سياسة واقتصاد',
  business: 'أعمال وإدارة',
  general: 'عام ويومي',
};

function parseInflections(raw?: string | string[] | null): string[] {
  if (!raw) return [];
  if (Array.isArray(raw)) {
    return raw.map((s) => String(s).trim()).filter(Boolean);
  }
  const str = String(raw).trim();
  if (!str) return [];
  // Preserve structured pipe-separated key:value pairs (e.g., v2:ran|v3:run|ing:running|s3:runs)
  if (str.includes('|')) {
    return str
      .split('|')
      .map((s) => s.trim())
      .filter(Boolean);
  }
  return str
    .split(/[,،;]+/)
    .map((s) => s.trim())
    .filter(Boolean);
}

function cleanEnDef(raw?: string | null): string {
  if (!raw) return '';
  const trimmed = raw.trim();
  if (/^FreeDict\s+(Arabic[–-]English|English[–-]Arabic)\s+Lexicon/i.test(trimmed)) {
    return '';
  }
  return trimmed;
}

export async function searchDictionary(
  query: string,
  filter: DictionaryFilter = 'all'
): Promise<DictionarySearchResponse> {
  if (isTauriRuntime()) {
    try {
      const raw = await invoke<{
        query: string;
        exact_matches?: Array<{
          pos: string;
          entries: Array<{
            word: string;
            phonetic?: string;
            phonetics?: string;
            inflections?: string | string[];
            en_definition?: string;
            ar_translation?: string;
            example_en?: string;
            example_ar?: string;
          }>;
        }>;
        compound_matches?: Array<{
          word: string;
          pos?: string;
          en_definition?: string;
          ar_translation?: string;
        }>;
        partial_matches?: Array<{
          word: string;
          pos?: string;
          en_definition?: string;
          ar_translation?: string;
        }>;
        acronyms?: Array<{
          domain: string;
          entries: Array<{
            acronym: string;
            full_form: string;
            ar_meaning?: string;
            ar_translation?: string;
            description?: string;
          }>;
        }>;
      }>('lookup_dictionary', { query, filter });

      const exactGroups = raw.exact_matches ?? [];
      const firstEntry = exactGroups[0]?.entries?.[0];
      const partialMatches: DictionaryMatchItem[] = (raw.partial_matches ?? []).map((p) => ({
        term: p.word,
        pos: p.pos,
        enDefinition: cleanEnDef(p.en_definition) || undefined,
        arTranslation: p.ar_translation ?? '',
      }));
      const compoundMatches: DictionaryMatchItem[] = (raw.compound_matches ?? []).map((c) => ({
        term: c.word,
        pos: c.pos,
        enDefinition: cleanEnDef(c.en_definition) || undefined,
        arTranslation: c.ar_translation ?? '',
      }));

      const dictionaryEntry: DictionaryEntry | null =
        exactGroups.length > 0 && firstEntry
          ? {
              word: firstEntry.word,
              phonetic: firstEntry.phonetics || firstEntry.phonetic || undefined,
              inflections: parseInflections(firstEntry.inflections),
              exactSenses: exactGroups.flatMap((g) =>
                (g.entries ?? []).map((e) => ({
                  pos: g.pos,
                  enDefinition: cleanEnDef(e.en_definition),
                  arTranslation: e.ar_translation ?? '',
                  exampleEn: e.example_en || undefined,
                  exampleAr: e.example_ar || undefined,
                }))
              ),
              partialMatches,
              collocations: [],
            }
          : null;

      const acronymGroups = raw.acronyms ?? [];
      const acronymEntry: AcronymEntry | null =
        acronymGroups.length > 0
          ? {
              acronym:
                acronymGroups[0]?.entries?.[0]?.acronym ||
                query.trim().toUpperCase(),
              meanings: acronymGroups.flatMap((g) =>
                (g.entries ?? []).map((e) => ({
                  domain: g.domain,
                  domainAr: DOMAIN_LABELS_AR[g.domain.toLowerCase()] ?? g.domain,
                  fullForm: e.full_form,
                  arTranslation: e.ar_meaning || e.ar_translation || '',
                  descriptionAr: e.description,
                  descriptionEn: e.description,
                }))
              ),
            }
          : null;

      const suggestions: DictionarySearchResponse['suggestions'] = !dictionaryEntry
        ? partialMatches.slice(0, 12).map((pm) => ({
            term: pm.term,
            kind: 'word' as const,
            previewAr: pm.arTranslation,
          }))
        : [];

      return {
        query: raw.query,
        dictionaryEntry,
        acronymEntry,
        compoundMatches,
        partialMatches,
        suggestions,
      };
    } catch (err) {
      console.warn('[Hint IPC] lookup_dictionary fallback:', err);
    }
  }

  const clean = query.trim();
  if (!clean) {
    return {
      query: '',
      dictionaryEntry: null,
      acronymEntry: null,
      compoundMatches: [],
      partialMatches: [],
      suggestions: [],
    };
  }

  const lower = clean.toLowerCase();
  const upper = clean.toUpperCase();

  const dictionaryEntry =
    filter !== 'acronyms' ? MOCK_DICTIONARY[lower] ?? null : null;
  const acronymEntry =
    filter !== 'dictionary' ? MOCK_ACRONYMS[upper] ?? null : null;

  const compoundMatches: DictionaryMatchItem[] = dictionaryEntry
    ? [
        ...dictionaryEntry.partialMatches.filter((pm) => pm.term.includes(' ')),
        ...dictionaryEntry.collocations.map((c) => ({
          term: c.phrase,
          arTranslation: c.arTranslation,
        })),
      ]
    : [];
  const partialMatches: DictionaryMatchItem[] = dictionaryEntry
    ? dictionaryEntry.partialMatches.filter((pm) => !pm.term.includes(' '))
    : [];

  const suggestions: DictionarySearchResponse['suggestions'] = [];
  if (filter !== 'acronyms') {
    Object.values(MOCK_DICTIONARY).forEach((entry) => {
      if (entry.word.includes(lower) && entry.word !== lower) {
        suggestions.push({
          term: entry.word,
          kind: 'word',
          previewAr: entry.exactSenses[0]?.arTranslation ?? '',
        });
      }
    });
  }
  if (filter !== 'dictionary') {
    Object.values(MOCK_ACRONYMS).forEach((entry) => {
      if (entry.acronym.includes(upper) && entry.acronym !== upper) {
        suggestions.push({
          term: entry.acronym,
          kind: 'acronym',
          previewAr: entry.meanings[0]?.arTranslation ?? '',
        });
      }
    });
  }

  return {
    query: clean,
    dictionaryEntry,
    acronymEntry,
    compoundMatches,
    partialMatches,
    suggestions,
  };
}

interface RustModelTierInfo {
  id: string;
  name: string;
  name_ar: string;
  engine_desc: string;
  size_label: string;
  recommended_for: string;
  installed: boolean;
  is_active: boolean;
  path?: string | null;
  file_count: number;
  size_bytes: number;
}

function formatBytesMb(bytes: number, fallback: string): string {
  if (!bytes || bytes <= 0) return fallback;
  const mb = bytes / (1024 * 1024);
  return `${mb.toFixed(mb < 100 ? 1 : 0)} MB`;
}

export async function listModels(): Promise<ModelTierInfo[]> {
  if (isTauriRuntime()) {
    try {
      const raw = await invoke<RustModelTierInfo[]>('list_models');
      return raw.map((r) => {
        const mock = MOCK_MODELS.find((m) => m.id === r.id);
        return {
          id: (r.id as ModelTierInfo['id']),
          nameAr: r.name_ar || mock?.nameAr || r.name,
          nameEn: r.name || mock?.nameEn || r.id,
          subtitleAr: r.engine_desc || mock?.subtitleAr || '',
          subtitleEn: r.engine_desc || mock?.subtitleEn || '',
          sizeLabel: r.installed ? formatBytesMb(r.size_bytes, r.size_label) : r.size_label,
          ramLabel: mock?.ramLabel ?? '—',
          status: r.is_active ? 'active' : r.installed ? 'downloaded' : 'not_downloaded',
          recommended: r.id === 'mozilla',
          cloudOptional: r.id === 'cloud',
          notesAr: r.recommended_for || mock?.notesAr || '',
          notesEn: mock?.notesEn || r.recommended_for || '',
        };
      });
    } catch (err) {
      console.warn('[Hint IPC] list_models fallback:', err);
    }
  }
  return MOCK_MODELS;
}

export async function setActiveModel(tierId: string): Promise<boolean> {
  if (isTauriRuntime()) {
    try {
      await invoke('set_active_model', { tier_id: tierId });
      return true;
    } catch (err) {
      console.warn('[Hint IPC] set_active_model failed:', err);
      return false;
    }
  }
  return true;
}

export async function exportHintmodel(tierId: string, destPath: string): Promise<string | null> {
  if (isTauriRuntime()) {
    try {
      return await invoke<string>('export_hintmodel', {
        tier_id: tierId,
        dest_path: destPath,
      });
    } catch (err) {
      console.warn('[Hint IPC] export_hintmodel failed:', err);
      return null;
    }
  }
  return null;
}

export async function importHintmodel(srcPath: string): Promise<string | null> {
  if (isTauriRuntime()) {
    try {
      return await invoke<string>('import_hintmodel', { src_path: srcPath });
    } catch (err) {
      console.warn('[Hint IPC] import_hintmodel failed:', err);
      return null;
    }
  }
  return null;
}

export async function listHistory(): Promise<HistoryItem[]> {
  if (isTauriRuntime()) {
    try {
      const raw = await invoke<
        Array<{
          id: number;
          source_text?: string;
          sourceText?: string;
          translated_text?: string;
          translatedText?: string;
          source_lang?: string;
          sourceLang?: string;
          target_lang?: string;
          targetLang?: string;
          source_type?: string;
          source?: string;
          is_favorite?: boolean;
          isFavorite?: boolean;
          created_at?: string;
          createdAt?: string;
        }>
      >('list_history', {});
      return raw.map((r) => ({
        id: r.id,
        sourceText: r.sourceText ?? r.source_text ?? '',
        translatedText: r.translatedText ?? r.translated_text ?? '',
        sourceLang: (r.sourceLang ?? r.source_lang) === 'ar' ? 'ar' : 'en',
        targetLang: (r.targetLang ?? r.target_lang) === 'en' ? 'en' : 'ar',
        source: ((r.source ?? r.source_type ?? 'pane') as HistoryItem['source']),
        engineUsed: 'sqlite_history',
        isFavorite: Boolean(r.isFavorite ?? r.is_favorite),
        createdAt: r.createdAt ?? r.created_at ?? new Date().toISOString(),
      }));
    } catch (err) {
      console.warn('[Hint IPC] list_history fallback:', err);
    }
  }
  return MOCK_HISTORY;
}

async function loadVoicesAsync(): Promise<SpeechSynthesisVoice[]> {
  if (typeof window === 'undefined' || !('speechSynthesis' in window)) return [];
  const immediate = window.speechSynthesis.getVoices();
  if (immediate.length > 0) return immediate;
  return new Promise((resolve) => {
    const timer = window.setTimeout(() => {
      resolve(window.speechSynthesis.getVoices());
    }, 350);
    window.speechSynthesis.onvoiceschanged = () => {
      window.clearTimeout(timer);
      resolve(window.speechSynthesis.getVoices());
    };
  });
}

function pickBestVoice(
  voices: SpeechSynthesisVoice[],
  lang: 'ar' | 'en'
): SpeechSynthesisVoice | undefined {
  const prefix = lang === 'ar' ? 'ar' : 'en';
  const matching = voices.filter((v) => v.lang.toLowerCase().startsWith(prefix));
  if (matching.length === 0) return undefined;

  // Prefer natural/neural/online voices first, then clearer local voices
  const preferredOrder =
    lang === 'ar'
      ? ['natural', 'online', 'zariyah', 'hamed', 'shakir', 'salma', 'naayf', 'hoda']
      : ['natural', 'online', 'aria', 'jenny', 'guy', 'sonia', 'libby', 'hazel', 'david', 'zira'];

  for (const kw of preferredOrder) {
    const found = matching.find((v) => v.name.toLowerCase().includes(kw));
    if (found) return found;
  }
  return matching[0];
}

let activeTtsAudio: HTMLAudioElement | null = null;

export interface TtsCapabilities {
  hasArabic: boolean;
  hasEnglish: boolean;
  arabicEngine?: string;
  englishEngine?: string;
}

let cachedTtsCaps: TtsCapabilities | null = null;

export async function getTtsCapabilities(force = false): Promise<TtsCapabilities> {
  if (cachedTtsCaps && !force) return cachedTtsCaps;

  let backendHasAr = false;
  let backendHasEn = false;
  let arabicEngine: string | undefined;
  let englishEngine: string | undefined;

  if (isTauriRuntime()) {
    try {
      const raw = await invoke<{
        has_arabic?: boolean;
        has_english?: boolean;
        arabic_engine?: string | null;
        english_engine?: string | null;
      }>('get_tts_capabilities');
      backendHasAr = Boolean(raw.has_arabic);
      backendHasEn = Boolean(raw.has_english);
      arabicEngine = raw.arabic_engine ?? undefined;
      englishEngine = raw.english_engine ?? undefined;
    } catch {
      // ignore
    }
  }

  let webHasAr = false;
  let webHasEn = false;
  if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
    const voices = await loadVoicesAsync();
    webHasAr = Boolean(pickBestVoice(voices, 'ar'));
    webHasEn = Boolean(pickBestVoice(voices, 'en'));
  }

  cachedTtsCaps = {
    hasArabic: backendHasAr || webHasAr,
    hasEnglish: backendHasEn || webHasEn,
    arabicEngine: arabicEngine ?? (webHasAr ? 'Web Speech' : undefined),
    englishEngine: englishEngine ?? (webHasEn ? 'Web Speech' : undefined),
  };
  return cachedTtsCaps;
}

export function useTtsCapabilities(): TtsCapabilities {
  const [caps, setCaps] = useState<TtsCapabilities>(
    cachedTtsCaps ?? { hasArabic: false, hasEnglish: true }
  );
  useEffect(() => {
    let active = true;
    void getTtsCapabilities().then((res) => {
      if (active) setCaps(res);
    });
    return () => {
      active = false;
    };
  }, []);
  return caps;
}

export async function speakText(text: string, lang: 'ar' | 'en'): Promise<boolean> {
  const clean = text.trim();
  if (!clean) return false;

  // Stop any currently playing Web Speech or Piper WAV audio
  if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
    try {
      window.speechSynthesis.cancel();
    } catch {
      // ignore
    }
  }
  if (activeTtsAudio) {
    try {
      activeTtsAudio.pause();
      activeTtsAudio.currentTime = 0;
    } catch {
      // ignore
    }
    activeTtsAudio = null;
  }

  // Prefer local offline Piper TTS for Arabic when installed
  if (lang === 'ar' && isTauriRuntime()) {
    try {
      const res = await invoke<{
        spoken?: boolean;
        audio_base64?: string | null;
      }>('tts_speak', { text: clean, lang: 'ar' });
      if (res.audio_base64) {
        const audio = new Audio(`data:audio/wav;base64,${res.audio_base64}`);
        activeTtsAudio = audio;
        audio.onended = () => {
          if (activeTtsAudio === audio) activeTtsAudio = null;
        };
        await audio.play();
        return true;
      }
      if (res.spoken) return true;
    } catch (err) {
      console.warn('[Hint TTS] Piper Arabic speak failed:', err);
    }
  }

  if (typeof window !== 'undefined' && 'speechSynthesis' in window) {
    try {
      const voices = await loadVoicesAsync();
      const matched = pickBestVoice(voices, lang);

      // Avoid garbled output: never feed Arabic text into an English-only voice
      if (lang === 'ar' && !matched) {
        return false;
      }

      const utter = new SpeechSynthesisUtterance(clean);
      utter.lang = matched?.lang || (lang === 'ar' ? 'ar-SA' : 'en-GB');
      if (matched) utter.voice = matched;
      const wordCount = clean.split(/\s+/).length;
      utter.rate = wordCount <= 2 ? 0.86 : 0.94;
      utter.pitch = 1.0;
      utter.volume = 1.0;
      window.speechSynthesis.speak(utter);
      return true;
    } catch (err) {
      console.warn('[Hint TTS] Web SpeechSynthesis failed:', err);
    }
  }

  if (lang === 'en' && isTauriRuntime()) {
    try {
      const res = await invoke<{ spoken?: boolean }>('tts_speak', { text: clean, lang });
      return Boolean(res.spoken);
    } catch (err) {
      console.warn('[Hint IPC] tts_speak failed:', err);
    }
  }
  return false;
}

export async function triggerRegionOcr(rect: {
  x: number;
  y: number;
  width: number;
  height: number;
}): Promise<string | null> {
  if (isTauriRuntime()) {
    try {
      return await invoke<string>('ocr_screen_region', rect);
    } catch (err) {
      console.warn('[Hint IPC] ocr_screen_region fallback:', err);
    }
  }
  return null;
}

export async function closeFloatingWindow(label: string): Promise<void> {
  if (isTauriRuntime()) {
    try {
      await invoke('hide_window', { label });
    } catch (err) {
      console.warn('[Hint IPC] hide_window fallback:', err);
    }
  }
}

export async function openMainWindow(_tab?: string): Promise<void> {
  if (isTauriRuntime()) {
    try {
      await invoke('show_main_window');
    } catch (err) {
      console.warn('[Hint IPC] show_main_window fallback:', err);
    }
  }
}

export async function openMainWindowWithText(text?: string): Promise<void> {
  const clean = (text ?? '').trim();
  if (isTauriRuntime()) {
    try {
      const { emit } = await import('@tauri-apps/api/event');
      await emit('hint://open-in-translator', { text: clean });
    } catch (err) {
      console.warn('[Hint IPC] emit hint://open-in-translator failed:', err);
    }
    try {
      await invoke('show_main_window');
    } catch (err) {
      console.warn('[Hint IPC] show_main_window fallback:', err);
    }
  }
}

export async function getTypingDiagnostics(): Promise<TypingDiagnostics | null> {
  if (isTauriRuntime()) {
    try {
      const raw = await invoke<{
        hook_installed?: boolean;
        events_received?: number;
        last_key_ms?: number | null;
        last_proc?: string | null;
        last_prefix?: string;
        last_suggestion_count?: number;
        last_rule_mode?: string;
      }>('get_typing_diagnostics');
      return {
        hookInstalled: Boolean(raw.hook_installed),
        eventsReceived: Number(raw.events_received ?? 0),
        lastKeyMs: raw.last_key_ms ?? null,
        lastProc: raw.last_proc ?? null,
        lastPrefix: raw.last_prefix ?? '',
        lastSuggestionCount: Number(raw.last_suggestion_count ?? 0),
        lastRuleMode: raw.last_rule_mode ?? '',
      };
    } catch (err) {
      console.warn('[Hint IPC] get_typing_diagnostics failed:', err);
      return null;
    }
  }
  return null;
}

export async function getLearnedTypingStats(): Promise<{ words: number; pairs: number } | null> {
  if (isTauriRuntime()) {
    try {
      return await invoke<{ words: number; pairs: number }>('get_learned_typing_stats');
    } catch {
      return null;
    }
  }
  return null;
}

export async function clearLearnedTyping(): Promise<void> {
  if (isTauriRuntime()) {
    try {
      await invoke('clear_learned_typing');
    } catch {
      // ignore
    }
  }
}

export interface PageLayoutBlock {
  id: number;
  x_pct: number;
  y_pct: number;
  w_pct: number;
  h_pct: number;
  original: string;
  translated: string;
  bg_hex: string;
  text_hex: string;
  font_scale: number;
  is_heading: boolean;
  is_bold?: boolean;
  is_italic?: boolean;
  has_bullets?: boolean;
}

export interface DocumentSegment {
  index: number;
  original: string;
  translated: string;
  page_width?: number | null;
  page_height?: number | null;
  page_image_base64?: string | null;
  layout_blocks?: PageLayoutBlock[];
}

export interface DocumentPreviewResult {
  file_name: string;
  file_type: string;
  segments: DocumentSegment[];
  total_segments: number;
  notice?: string | null;
}

export function detectOppositeTargetLang(
  segments: Array<{ original: string }>
): 'ar' | 'en' {
  let arCount = 0;
  let enCount = 0;
  for (const s of segments) {
    const sample = s.original.slice(0, 1200);
    for (const ch of sample) {
      const code = ch.charCodeAt(0);
      if (code >= 0x0600 && code <= 0x06ff) arCount += 1;
      else if ((code >= 65 && code <= 90) || (code >= 97 && code <= 122)) enCount += 1;
    }
  }
  return arCount >= enCount && arCount > 0 ? 'en' : 'ar';
}

export async function translateDocumentPage(
  segment: DocumentSegment,
  targetLang: 'ar' | 'en' | 'auto'
): Promise<DocumentSegment> {
  if (isTauriRuntime()) {
    try {
      return await invoke<DocumentSegment>('translate_document_page', {
        segment,
        target_lang: targetLang,
      });
    } catch (err) {
      console.warn('[Hint IPC] translate_document_page failed:', err);
    }
  }
  const fallbackTarget =
    targetLang === 'auto' ? detectOppositeTargetLang([segment]) : targetLang;
  const res = await translateText({
    text: segment.original,
    sourceLang: 'auto',
    targetLang: fallbackTarget,
    source: 'doc',
  });
  return { ...segment, translated: res.translatedText };
}

export async function readDocumentBytes(path: string): Promise<Uint8Array | null> {
  if (isTauriRuntime()) {
    try {
      const bytes = await invoke<number[]>('read_document_bytes', { path });
      return new Uint8Array(bytes);
    } catch (err) {
      console.warn('[Hint IPC] read_document_bytes failed:', err);
      return null;
    }
  }
  return null;
}

export async function extractDocument(path: string): Promise<DocumentPreviewResult | null> {
  if (isTauriRuntime()) {
    try {
      return await invoke<DocumentPreviewResult>('extract_document', { path });
    } catch (err) {
      console.warn('[Hint IPC] extract_document failed:', err);
      return null;
    }
  }
  return null;
}

export async function translateDocument(
  path: string,
  targetLang: 'ar' | 'en'
): Promise<DocumentPreviewResult | null> {
  if (isTauriRuntime()) {
    try {
      return await invoke<DocumentPreviewResult>('translate_document', {
        path,
        target_lang: targetLang,
      });
    } catch (err) {
      console.warn('[Hint IPC] translate_document failed:', err);
      return null;
    }
  }
  return null;
}

export async function exportDocument(
  fileName: string,
  options: DocumentExportFormat,
  segments: DocumentSegment[] = [],
  fonts?: { arabicFont?: string; englishFont?: string; fontScalePct?: number }
): Promise<string | null> {
  const safeBase = fileName.replace(/\.[^.]+$/, '') || 'hint-document';
  const ext = options.format === 'pdf' ? 'html' : options.format;
  const defaultName = `${safeBase}.${options.mode}.${ext}`;

  if (isTauriRuntime()) {
    try {
      const { save } = await import('@tauri-apps/plugin-dialog');
      const filterName =
        ext === 'docx'
          ? 'Word Document'
          : ext === 'html'
            ? 'Printable HTML (PDF)'
            : 'Markdown Document';
      const chosen = await save({
        defaultPath: defaultName,
        filters: [{ name: filterName, extensions: [ext] }],
      });
      if (!chosen) return null;
      return await invoke<string>('export_document', {
        segments,
        dest_path: chosen,
        mode: options.mode,
        format: ext,
        font_family_ar: fonts?.arabicFont ?? null,
        font_family_en: fonts?.englishFont ?? null,
        font_scale_pct: fonts?.fontScalePct ?? null,
      });
    } catch (err) {
      console.warn('[Hint IPC] export_document error:', err);
      return null;
    }
  }

  // Browser fallback: download a real file
  try {
    const escapeHtml = (s: string) =>
      s
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;')
        .replace(/'/g, '&#39;');
    const bilingual = options.mode === 'bilingual';
    const content =
      ext === 'html'
        ? `<!DOCTYPE html><html lang="ar"><head><meta charset="UTF-8"><title>${escapeHtml(safeBase)}</title><style>body{font-family:'Segoe UI','Noto Sans Arabic',sans-serif;margin:32px;line-height:1.7}.row{display:grid;grid-template-columns:1fr 1fr;gap:20px;border-bottom:1px solid #e5e0d5;padding:12px 0}</style></head><body><h1>${escapeHtml(safeBase)}</h1>${segments
            .map((s) =>
              bilingual
                ? `<div class="row"><div dir="ltr">${escapeHtml(s.original).replace(/\n/g, '<br/>')}</div><div dir="rtl">${escapeHtml(s.translated).replace(/\n/g, '<br/>')}</div></div>`
                : `<div dir="rtl" style="padding:12px 0;border-bottom:1px solid #eee">${escapeHtml(s.translated).replace(/\n/g, '<br/>')}</div>`
            )
            .join('')}</body></html>`
        : segments
            .map((s) =>
              bilingual
                ? `> ${s.original.replace(/\n/g, '\n> ')}\n\n${s.translated}`
                : s.translated
            )
            .join('\n\n---\n\n');
    const mime =
      ext === 'html' ? 'text/html;charset=utf-8' : 'text/markdown;charset=utf-8';
    const blob = new Blob([content], { type: mime });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = defaultName;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
    URL.revokeObjectURL(url);
    return defaultName;
  } catch {
    return null;
  }
}

export async function listKeybindings(): Promise<Keybinding[] | null> {
  if (isTauriRuntime()) {
    try {
      const raw = await invoke<
        Array<{ action_id: string; shortcut: string; default_shortcut: string }>
      >('list_keybindings');
      return raw.map((r) => ({
        action: r.action_id as ShortcutAction,
        shortcut: r.shortcut,
        defaultShortcut: r.default_shortcut,
        enabled: true,
      }));
    } catch (err) {
      console.warn('[Hint IPC] list_keybindings failed:', err);
      return null;
    }
  }
  return null;
}

export async function saveKeybinding(
  action: ShortcutAction,
  shortcut: string
): Promise<boolean> {
  const res = await saveKeybindingDetailed(action, shortcut);
  return res.ok;
}

export async function saveKeybindingDetailed(
  action: ShortcutAction,
  shortcut: string
): Promise<{ ok: boolean; error?: string; note?: string }> {
  if (isTauriRuntime()) {
    try {
      const status = await invoke<Record<string, { active?: boolean; error?: string | null }>>(
        'update_keybinding',
        { action_id: action, shortcut }
      );
      const entry = status?.[action];
      return {
        ok: true,
        note: entry?.error ?? undefined,
      };
    } catch (err) {
      console.warn('[Hint IPC] update_keybinding failed:', err);
      return { ok: false, error: String(err) };
    }
  }
  return { ok: true };
}

export async function syncGlossary(items: GlossaryEntry[]): Promise<void> {
  if (isTauriRuntime() && items.length > 0) {
    try {
      for (const item of items) {
        await invoke('upsert_glossary', {
          term: item.term,
          preferred_translation: item.preferredTranslation,
          case_sensitive: item.caseSensitive,
        });
      }
    } catch {
      // ignore in fallback
    }
  }
}

export async function deleteGlossaryBackend(id: number): Promise<void> {
  if (isTauriRuntime()) {
    try {
      await invoke('delete_glossary', { id });
    } catch {
      // ignore in fallback
    }
  }
}

export async function syncAppRules(rules: AppRule[]): Promise<void> {
  if (isTauriRuntime() && rules.length > 0) {
    try {
      for (const rule of rules) {
        await invoke('upsert_app_rule', {
          process_name: rule.processName,
          mode: rule.mode,
        });
      }
    } catch {
      // ignore in fallback
    }
  }
}

export async function upsertAppRuleBackend(rule: AppRule): Promise<void> {
  if (isTauriRuntime()) {
    try {
      await invoke('upsert_app_rule', {
        process_name: rule.processName,
        mode: rule.mode,
      });
    } catch {
      // ignore in fallback
    }
  }
}

export async function setAppSetting(key: string, value: string): Promise<void> {
  if (isTauriRuntime()) {
    try {
      await invoke('set_app_setting', { key, value });
    } catch {
      // ignore in fallback
    }
  }
}

export async function getAppStatus(): Promise<{
  locale?: string;
  typing_enabled?: boolean;
  word_segmentation?: boolean;
  code_aware_mode?: 'auto_pause' | 'code_keywords_only';
  smart_routing?: boolean;
  autostart_enabled?: boolean;
  typing_accept_key?: string;
  typing_nav_mode?: string;
} | null> {
  if (isTauriRuntime()) {
    try {
      return await invoke('get_app_status');
    } catch {
      return null;
    }
  }
  return null;
}

export async function toggleHistoryFavoriteBackend(id: number): Promise<void> {
  if (isTauriRuntime()) {
    try {
      await invoke('toggle_history_favorite', { id });
    } catch {
      // ignore
    }
  }
}

export async function deleteHistoryItemBackend(id: number): Promise<void> {
  if (isTauriRuntime()) {
    try {
      await invoke('delete_history_item', { id });
    } catch {
      // ignore
    }
  }
}

export async function clearHistoryBackend(
  keepFavorites = false,
  sourceType?: string
): Promise<void> {
  if (isTauriRuntime()) {
    try {
      await invoke('clear_history', {
        keep_favorites: keepFavorites,
        source_type: sourceType ?? null,
      });
    } catch {
      // ignore
    }
  }
}

export async function syncKeybindings(bindings: Keybinding[]): Promise<void> {
  if (isTauriRuntime()) {
    try {
      for (const b of bindings) {
        await invoke('update_keybinding', {
          action_id: b.action,
          shortcut: b.shortcut,
        });
      }
    } catch {
      // ignore in fallback
    }
  }
}

export async function getTypingSuggestions(prefix: string): Promise<SuggestionItem[]> {
  if (isTauriRuntime()) {
    try {
      const raw = await invoke<{
        suggestions: string[];
        segmented?: boolean;
        code_detected?: boolean;
      }>('suggest_typing', { input: prefix });
      return (raw.suggestions ?? []).map((text, idx) => ({
        index: idx + 1,
        text,
        kind: raw.segmented
          ? 'segmentation'
          : raw.code_detected
          ? 'code'
          : 'completion',
      }));
    } catch {
      // ignore
    }
  }
  return MOCK_SUGGESTIONS;
}
