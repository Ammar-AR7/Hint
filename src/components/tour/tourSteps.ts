import type { NavTab } from '@/types';

export const TOUR_STORAGE_KEY = 'hint_tour_completed_v1';
export const TOUR_START_EVENT = 'hint://start-tour';

export type TourAccent = 'primary' | 'secondary' | 'accent';

export type TourIconName =
  | 'sparkles'
  | 'languages'
  | 'book'
  | 'file'
  | 'pointer'
  | 'keyboard'
  | 'layers'
  | 'palette';

export interface LocalizedText {
  ar: string;
  en: string;
}

export interface TourHighlight {
  ar: string;
  en: string;
  kbd?: string;
}

export interface TourStep {
  id: string;
  tab: NavTab;
  placement: 'center' | 'corner';
  accent: TourAccent;
  icon: TourIconName;
  screenLabel: LocalizedText;
  badge: LocalizedText;
  title: LocalizedText;
  description: LocalizedText;
  highlights: TourHighlight[];
  tip?: LocalizedText;
}

export const TOUR_STEPS: TourStep[] = [
  {
    id: 'welcome',
    tab: 'translator',
    placement: 'center',
    accent: 'secondary',
    icon: 'sparkles',
    screenLabel: {
      ar: 'نظرة عامة',
      en: 'Overview',
    },
    badge: {
      ar: 'أوفلاين 100% • خصوصية كاملة على جهازك',
      en: '100% Offline • Complete Privacy on Your Device',
    },
    title: {
      ar: 'مرحبًا بك في Hint',
      en: 'Welcome to Hint',
    },
    description: {
      ar: 'ترجمة فورية، قاموس شامل، ومساعد كتابة ذكي تعمل جميعها محليًا دون الحاجة إلى إنترنت أو إرسال نصوصك لأي خادم. دعنا نأخذ جولة سريعة على أهم الشاشات.',
      en: 'Instant translation, a rich dictionary, and a smart typing assistant — all running locally with no internet required and zero text leaving your device. Let’s take a quick tour.',
    },
    highlights: [
      {
        ar: 'مترجم فوري وقارئ PDF ومستندات',
        en: 'Instant translator & PDF/document reader',
      },
      {
        ar: 'قاموس عربي ↔ إنجليزي بأكثر من 140 ألف مدخل',
        en: 'Arabic ↔ English dictionary with 140K+ entries',
      },
      {
        ar: 'مساعد كتابة شامل في تطبيقاتك اليومية',
        en: 'System-wide typing assistant for everyday apps',
      },
    ],
    tip: {
      ar: 'يمكنك إعادة تشغيل هذه الجولة في أي وقت من الشريط الجانبي أو الإعدادات.',
      en: 'You can replay this tour anytime from the sidebar or Settings.',
    },
  },
  {
    id: 'translator',
    tab: 'translator',
    placement: 'corner',
    accent: 'primary',
    icon: 'languages',
    screenLabel: {
      ar: 'المترجم الفوري',
      en: 'Translator',
    },
    badge: {
      ar: 'الترجمة النصية',
      en: 'Text Translation',
    },
    title: {
      ar: 'المترجم الفوري والترجمة التلقائية',
      en: 'Instant Translator & Auto-Translate',
    },
    description: {
      ar: 'اكتب أو الصق أي نص بالعربية أو الإنجليزية واحصل على ترجمة محلية هادئة وسريعة، مع تحكّم كامل بين الترجمة اليدوية أو التلقائية.',
      en: 'Type or paste Arabic or English text for calm, fast local translation — switch freely between manual and automatic modes.',
    },
    highlights: [
      {
        ar: 'فعّل مربع «ترجمة تلقائية» بجانب زر الترجمة ليترجم أثناء الكتابة تلقائيًا.',
        en: 'Check “Auto-translate” beside the Translate button to translate as you type.',
      },
      {
        ar: 'درع الكود (تحت «خيارات متقدمة»): يحفظ الأكواد والروابط كما هي دون تشويه.',
        en: 'Code Shield (under Advanced Options): keeps code blocks and URLs intact verbatim.',
      },
      {
        ar: 'التوجيه الذكي (تحت «خيارات متقدمة»): يختار أنسب نموذج لغوي محلي حسب طول النص وتعقيده.',
        en: 'Smart Routing (under Advanced Options): picks the best local language model for text length and complexity.',
      },
    ],
  },
  {
    id: 'dictionary',
    tab: 'dictionary',
    placement: 'corner',
    accent: 'secondary',
    icon: 'book',
    screenLabel: {
      ar: 'القاموس والاختصارات',
      en: 'Dictionary',
    },
    badge: {
      ar: 'أسلوب VerbAce',
      en: 'VerbAce Style',
    },
    title: {
      ar: 'القاموس والاختصارات أوفلاين',
      en: 'Offline Dictionary & Acronyms',
    },
    description: {
      ar: 'ابحث بالعربية أو الإنجليزية في قاعدة تضم أكثر من 140 ألف مدخل محلي مع عرض منظم وواضح للمعاني والتعبيرات المرتبطة.',
      en: 'Look up Arabic or English terms across 140K+ offline entries with clean, grouped meanings and related expressions.',
    },
    highlights: [
      {
        ar: 'نطق صوتي (IPA) وتصريفات الكلمات ومعاني مرتبة حسب نوع الكلمة.',
        en: 'IPA phonetics, word inflections, and meanings grouped by part of speech.',
      },
      {
        ar: 'كلمات وتعبيرات مركّبة، ومطابقات جزئية سريعة كأزرار قابلة للنقر.',
        en: 'Compound phrases plus compact clickable partial-match chips.',
      },
      {
        ar: 'محلّل اختصارات متعدد المجالات مثل API وMRI وWHO وAI.',
        en: 'Multi-domain acronym resolver covering terms like API, MRI, WHO, and AI.',
      },
    ],
  },
  {
    id: 'pdf',
    tab: 'pdf',
    placement: 'corner',
    accent: 'accent',
    icon: 'file',
    screenLabel: {
      ar: 'المستندات وPDF',
      en: 'Documents & PDF',
    },
    badge: {
      ar: 'المستندات والـ OCR',
      en: 'Documents & OCR',
    },
    title: {
      ar: 'معاينة وترجمة PDF والمستندات',
      en: 'Preview & Translate PDF and Documents',
    },
    description: {
      ar: 'أضف ملفاتك مباشرة لقراءة النص الأصلي وترجمته جنبًا إلى جنب دون تعقيد أو رفع لأي موقع خارجي.',
      en: 'Drop your files right in to read and translate side by side with zero external uploads.',
    },
    highlights: [
      {
        ar: 'اسحب ملف PDF أو DOCX أو PPTX مباشرة إلى هذه الشاشة.',
        en: 'Drag & drop any PDF, DOCX, or PPTX file straight onto this screen.',
      },
      {
        ar: 'قراءة OCR تلقائية للصفحات المصوّرة وترجمة تلقائية صفحة بصفحة.',
        en: 'Automatic OCR for scanned pages and page-by-page auto translation.',
      },
      {
        ar: 'تصدير منسّق وجاهز للطباعة أو المشاركة بصيغ Word وPDF/HTML.',
        en: 'Clean, formatted exports to Word and PDF/HTML ready to share or print.',
      },
    ],
  },
  {
    id: 'popup',
    tab: 'translator',
    placement: 'corner',
    accent: 'primary',
    icon: 'pointer',
    screenLabel: {
      ar: 'النافذة المنبثقة',
      en: 'Quick Popup',
    },
    badge: {
      ar: 'وصول فوري من أي مكان',
      en: 'Instant Anywhere Access',
    },
    title: {
      ar: 'النافذة المنبثقة السريعة',
      en: 'Quick Floating Popup',
    },
    description: {
      ar: 'ترجم أي كلمة أثناء القراءة أو التصفح دون أن تغادر تطبيقك الحالي أو تفتح النافذة الرئيسية.',
      en: 'Translate words while reading or browsing without leaving your app or pulling up the main window.',
    },
    highlights: [
      {
        ar: 'حدّد أي كلمة واضغط الاختصار لتظهر نافذة صغيرة عند المؤشر فقط.',
        en: 'Select any word and press the shortcut to open a tiny popup right at the cursor.',
        kbd: 'Alt + Click',
      },
      {
        ar: 'زر التكبير ينقل الكلمة وترجمتها مباشرة إلى شاشة المترجم.',
        en: 'The Maximize button sends the word straight into the Translator pane.',
      },
      {
        ar: 'أغلق النافذة فورًا بالضغط على زر × أو لوحة المفاتيح.',
        en: 'Dismiss instantly anytime with × or the keyboard.',
        kbd: 'Esc',
      },
    ],
  },
  {
    id: 'typing',
    tab: 'settings',
    placement: 'corner',
    accent: 'secondary',
    icon: 'keyboard',
    screenLabel: {
      ar: 'مساعد الكتابة',
      en: 'Typing Assistant',
    },
    badge: {
      ar: 'عربي وإنجليزي',
      en: 'Arabic & English',
    },
    title: {
      ar: 'مساعد الكتابة الشامل',
      en: 'System-Wide Typing Assistant',
    },
    description: {
      ar: 'يساعدك على الكتابة بسرعة ودقة داخل أي تطبيق مسموح به، مع احترام خصوصية برامج كلمات المرور والطرفية.',
      en: 'Helps you type faster and cleaner in any allowed app, while respecting password managers and terminals.',
    },
    highlights: [
      {
        ar: 'تقسيم تلقائي للكلمات الملتصقة: «كيفحالك» ← «كيف حالك» و«helloworld» ← «hello world».',
        en: 'Automatic word splitting: “كيفحالك” → “كيف حالك” and “helloworld” → “hello world”.',
      },
      {
        ar: 'اقبل الاقتراح فورًا بالضغط على الزر أو النقر عليه مباشرة.',
        en: 'Accept a suggestion instantly by clicking it or pressing the key.',
        kbd: 'Tab',
      },
      {
        ar: 'قواعد البرامج: اختر لكل تطبيق (سماح / حظر / أكواد فقط) وتابع حالته المباشرة من الإعدادات.',
        en: 'Per-app rules (allow / block / code-only) plus live hook status inside Settings.',
      },
    ],
  },
  {
    id: 'models',
    tab: 'models',
    placement: 'corner',
    accent: 'primary',
    icon: 'layers',
    screenLabel: {
      ar: 'إدارة النماذج والسجل',
      en: 'Models & History',
    },
    badge: {
      ar: 'سرعة محلية فائقة',
      en: 'Blazing Local Speed',
    },
    title: {
      ar: 'السجل والمفضلة وإدارة النماذج',
      en: 'History, Favorites & Local Models',
    },
    description: {
      ar: 'احتفظ بترجماتك المفضلة للرجوع إليها في لمح البصر، مع تحكّم كامل في النماذج المحلية على جهازك.',
      en: 'Keep favorite translations at your fingertips in milliseconds, and stay in complete control of your local models.',
    },
    highlights: [
      {
        ar: 'ذاكرة ترجمة فورية (< 2ms) مع تبويب السجل والمفضلة للبحث السريع.',
        en: 'Instant translation memory (< 2ms) with History and Favorites for fast recall.',
      },
      {
        ar: 'اختر وبدّل أي نموذج لغوي محلي أوفلاين، وعلى رأسها نموذج Mozilla Bergamot الأساسي.',
        en: 'Manage offline local language models, starting with the primary Mozilla Bergamot model.',
      },
      {
        ar: 'استورد أو صدّر حزم النماذج بسهولة بصيغة .hintmodel دون اتصال.',
        en: 'Import or export .hintmodel bundles easily to share or back up offline.',
      },
    ],
  },
  {
    id: 'customize',
    tab: 'settings',
    placement: 'corner',
    accent: 'accent',
    icon: 'palette',
    screenLabel: {
      ar: 'الإعدادات والتخصيص',
      en: 'Settings & Theme',
    },
    badge: {
      ar: 'جاهز للبدء',
      en: 'Ready to Go',
    },
    title: {
      ar: 'التخصيص الكامل على ذوقك',
      en: 'Full Customization Your Way',
    },
    description: {
      ar: 'اجعل Hint هادئًا ومريحًا لعينيك في القراءة والعمل اليومي، مع حرية كاملة في الخطوط والألوان والاختصارات.',
      en: 'Tailor Hint to feel calm and effortless for daily reading and writing — fonts, colors, and shortcuts.',
    },
    highlights: [
      {
        ar: 'التبديل بين الوضع الفاتح والداكن وألوان الهوية بضغطة واحدة.',
        en: 'Switch between Light and Dark modes and brand accent colors in one click.',
      },
      {
        ar: 'خطوط عربية وإنجليزية مستقلة مع إمكانية استيراد أي خط مثبت على جهازك.',
        en: 'Independent Arabic & English fonts with import support for your system fonts.',
      },
      {
        ar: 'تعديل اختصارات لوحة المفاتيح، وإعادة هذه الجولة في أي وقت من الشريط الجانبي أو الإعدادات!',
        en: 'Customize keyboard shortcuts and replay this tour anytime from the sidebar or Settings!',
      },
    ],
    tip: {
      ar: 'انتهت الجولة — نتمنى لك تجربة ترجمة وكتابة هادئة مع Hint.',
      en: 'You’re all set — enjoy calm, private translating and writing with Hint.',
    },
  },
];
