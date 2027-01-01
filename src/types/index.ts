export type Language = 'ar' | 'en';
export type ThemeMode = 'light' | 'dark';
export interface SavedCustomTheme {
  id: string;
  name: string;
  mode: ThemeMode;
  palette: {
    canvasBg: string;
    cardBg: string;
    cardBorder: string;
    titleColor: string;
    mutedColor: string;
    primaryAccent: string;
  };
  createdAt: number;
}
export type AccentColor = 'morning-blue' | 'offline-teal' | 'hint-amber' | (string & {});
export type ArabicFontFamily =
  | 'Noto Sans Arabic'
  | 'IBM Plex Sans Arabic'
  | 'Cairo'
  | 'Tajawal'
  | 'Tahoma'
  | 'Segoe UI'
  | (string & {});
export type EnglishFontFamily =
  | 'IBM Plex Sans Arabic'
  | 'Inter'
  | 'Plus Jakarta Sans'
  | 'Segoe UI'
  | 'Roboto'
  | 'JetBrains Mono'
  | 'system-ui'
  | (string & {});

export type NavTab =
  | 'translator'
  | 'dictionary'
  | 'pdf'
  | 'history'
  | 'models'
  | 'settings';

export type FloatingView = 'main' | 'translation-popup' | 'suggestion-bar' | 'region-capture';

export type LangCode = 'auto' | 'ar' | 'en';

export type ModelTierId = 'mozilla' | 'eco' | 'balanced' | 'pro' | 'cloud';
export type ModelStatus = 'not_downloaded' | 'downloaded' | 'active';

export interface ModelTierInfo {
  id: ModelTierId;
  nameAr: string;
  nameEn: string;
  subtitleAr: string;
  subtitleEn: string;
  sizeLabel: string;
  ramLabel: string;
  status: ModelStatus;
  recommended?: boolean;
  cloudOptional?: boolean;
  notesAr: string;
  notesEn: string;
}

export interface TranslationRequest {
  text: string;
  sourceLang: LangCode;
  targetLang: 'ar' | 'en';
  tier?: ModelTierId;
  smartRouting?: boolean;
  codeShield?: boolean;
  source?: HistorySource;
}

export interface TranslationResult {
  id?: number;
  sourceText: string;
  translatedText: string;
  detectedLang: 'ar' | 'en';
  targetLang: 'ar' | 'en';
  engineUsed: string;
  cacheHit: boolean;
  latencyMs: number;
  codeShieldCount: number;
  glossaryMatches: string[];
  modelLoaded: boolean;
  notice?: string;
}

export interface DictionarySense {
  pos: string; // e.g. 'adj', 'v', 'n', 'adv', 'phrase'
  enDefinition: string;
  arTranslation: string;
  exampleEn?: string;
  exampleAr?: string;
}

export interface DictionaryMatchItem {
  term: string;
  arTranslation: string;
  enDefinition?: string;
  pos?: string;
}

export interface DictionaryEntry {
  word: string;
  phonetic?: string;
  inflections?: string[];
  exactSenses: DictionarySense[];
  partialMatches: DictionaryMatchItem[];
  collocations: Array<{
    phrase: string;
    arTranslation: string;
  }>;
  isFavorite?: boolean;
}

export interface RecentLookupItem {
  term: string;
  preview: string;
  lang: 'ar' | 'en';
  ts: number;
}

export interface AcronymMeaning {
  domain: string;
  domainAr: string;
  fullForm: string;
  arTranslation: string;
  descriptionAr?: string;
  descriptionEn?: string;
}

export interface AcronymEntry {
  acronym: string;
  meanings: AcronymMeaning[];
  isFavorite?: boolean;
}

export type DictionaryFilter = 'all' | 'dictionary' | 'acronyms';

export interface DictionarySearchResponse {
  query: string;
  dictionaryEntry: DictionaryEntry | null;
  acronymEntry: AcronymEntry | null;
  compoundMatches: DictionaryMatchItem[];
  partialMatches: DictionaryMatchItem[];
  suggestions: Array<{
    term: string;
    kind: 'word' | 'acronym' | 'phrase';
    previewAr: string;
  }>;
}

export interface TypingDiagnostics {
  hookInstalled: boolean;
  eventsReceived: number;
  lastKeyMs: number | null;
  lastProc: string | null;
  lastPrefix: string;
  lastSuggestionCount: number;
  lastRuleMode: string;
}

export type HistorySource = 'popup' | 'pane' | 'ocr' | 'doc';

export interface HistoryItem {
  id: number;
  sourceText: string;
  translatedText: string;
  sourceLang: 'ar' | 'en';
  targetLang: 'ar' | 'en';
  source: HistorySource;
  engineUsed: string;
  isFavorite: boolean;
  createdAt: string;
}

export interface GlossaryEntry {
  id: number;
  term: string;
  preferredTranslation: string;
  keepAsIs: boolean;
  caseSensitive: boolean;
  notes?: string;
}

export type AppRuleMode = 'allow' | 'block' | 'code_only';

export interface AppRule {
  id: number;
  processName: string;
  displayName: string;
  mode: AppRuleMode;
  category?: string;
}

export type ShortcutAction =
  | 'instant_translate'
  | 'ocr_capture'
  | 'toggle_window'
  | 'toggle_typing';

export interface Keybinding {
  action: ShortcutAction;
  shortcut: string;
  defaultShortcut: string;
  enabled: boolean;
  conflictWith?: ShortcutAction | null;
}

export type CodeAwareMode = 'auto_pause' | 'code_keywords_only';

export interface TypingSettings {
  enabled: boolean;
  wordSegmentation: boolean;
  codeAwareMode: CodeAwareMode;
  maxSuggestions: number;
}

export interface SuggestionItem {
  index: number;
  text: string;
  kind: 'completion' | 'segmentation' | 'bilingual' | 'code';
  hint?: string;
}

export interface DocumentExportFormat {
  mode: 'bilingual' | 'translated_only';
  format: 'pdf' | 'docx' | 'md';
}

export interface DocumentPage {
  pageNumber: number;
  originalText: string;
  translatedText: string;
}

export interface ToastItem {
  id: string;
  message: string;
  type: 'info' | 'success' | 'warning' | 'error';
}
