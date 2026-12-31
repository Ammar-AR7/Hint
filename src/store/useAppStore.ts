import { create } from 'zustand';
import type {
  AccentColor,
  AppRule,
  AppRuleMode,
  ArabicFontFamily,
  EnglishFontFamily,
  GlossaryEntry,
  HistoryItem,
  Keybinding,
  Language,
  NavTab,
  ShortcutAction,
  ThemeMode,
  ToastItem,
  TypingSettings,
} from '@/types';

interface AppState {
  language: Language;
  theme: ThemeMode;
  accentColor: AccentColor;
  fontSize: number;
  arabicFont: ArabicFontFamily;
  englishFont: EnglishFontFamily;
  autostart: boolean;
  activeTab: NavTab;
  sidebarCollapsed: boolean;
  smartRouting: boolean;
  codeShield: boolean;
  pendingTranslatorText: string;
  pendingDictionaryQuery: string;
  typing: TypingSettings;
  history: HistoryItem[];
  glossary: GlossaryEntry[];
  appRules: AppRule[];
  keybindings: Keybinding[];
  activeModelId: string | null;
  activeModelTier: string | null;
  cloudApiKey: string;
  cloudEndpoint: string;
  toasts: ToastItem[];

  setLanguage: (lang: Language) => void;
  toggleLanguage: () => void;
  setTheme: (theme: ThemeMode) => void;
  toggleTheme: () => void;
  setAccentColor: (color: AccentColor) => void;
  setFontSize: (size: number) => void;
  setArabicFont: (font: ArabicFontFamily) => void;
  setEnglishFont: (font: EnglishFontFamily) => void;
  setAutostart: (enabled: boolean) => void;
  setActiveTab: (tab: NavTab) => void;
  setSidebarCollapsed: (collapsed: boolean) => void;
  toggleSidebar: () => void;
  setSmartRouting: (enabled: boolean) => void;
  setActiveModelId: (id: string | null) => void;
  setActiveModelTier: (tier: string | null) => void;
  setCodeShield: (enabled: boolean) => void;
  setPendingTranslatorText: (text: string) => void;
  setPendingDictionaryQuery: (query: string) => void;
  updateTyping: (patch: Partial<TypingSettings>) => void;
  setHistory: (items: HistoryItem[]) => void;
  addHistoryItem: (item: HistoryItem) => void;
  toggleHistoryFavorite: (id: number) => void;
  deleteHistoryItem: (id: number) => void;
  clearHistory: () => void;
  setGlossary: (items: GlossaryEntry[]) => void;
  upsertGlossaryEntry: (entry: Omit<GlossaryEntry, 'id'> & { id?: number }) => void;
  deleteGlossaryEntry: (id: number) => void;
  setAppRules: (rules: AppRule[]) => void;
  updateAppRuleMode: (id: number, mode: AppRuleMode) => void;
  setKeybindings: (bindings: Keybinding[]) => void;
  updateKeybinding: (action: ShortcutAction, shortcut: string) => void;
  resetKeybinding: (action: ShortcutAction) => void;
  resetAllKeybindings: () => void;
  setCloudConfig: (apiKey: string, endpoint: string) => void;
  pushToast: (message: string, type?: ToastItem['type']) => void;
  dismissToast: (id: string) => void;
}

const DEFAULT_KEYBINDINGS: Keybinding[] = [
  {
    action: 'instant_translate',
    shortcut: 'Alt+Q',
    defaultShortcut: 'Alt+Q',
    enabled: true,
  },
  {
    action: 'ocr_capture',
    shortcut: 'Ctrl+Shift+O',
    defaultShortcut: 'Ctrl+Shift+O',
    enabled: true,
  },
  {
    action: 'toggle_window',
    shortcut: 'Ctrl+Alt+H',
    defaultShortcut: 'Ctrl+Alt+H',
    enabled: true,
  },
  {
    action: 'toggle_typing',
    shortcut: 'Ctrl+Shift+T',
    defaultShortcut: 'Ctrl+Shift+T',
    enabled: true,
  },
];

function computeConflicts(bindings: Keybinding[]): Keybinding[] {
  return bindings.map((b) => {
    const normalized = b.shortcut.trim().toLowerCase();
    const conflict = bindings.find(
      (other) =>
        other.action !== b.action &&
        other.shortcut.trim().toLowerCase() === normalized &&
        normalized.length > 0
    );
    return { ...b, conflictWith: conflict ? conflict.action : null };
  });
}

function applyDomPreferences(state: {
  language: Language;
  theme: ThemeMode;
  accentColor: AccentColor;
  fontSize: number;
  arabicFont: ArabicFontFamily;
  englishFont: EnglishFontFamily;
}) {
  if (typeof document === 'undefined') return;
  const html = document.documentElement;
  html.lang = state.language;
  html.dir = state.language === 'ar' ? 'rtl' : 'ltr';
  html.classList.toggle('dark', state.theme === 'dark');
  html.classList.toggle('light', state.theme !== 'dark');
  if (state.accentColor.startsWith('#')) {
    html.removeAttribute('data-accent');
    html.style.setProperty('--primary-color', state.accentColor);
    html.style.setProperty('--color-primary', state.accentColor);
    html.style.setProperty('--brand-primary', state.accentColor);
    html.style.setProperty('--color-primary-foreground', '#FFFFFF');
  } else {
    html.style.removeProperty('--primary-color');
    html.style.removeProperty('--color-primary');
    html.style.removeProperty('--brand-primary');
    html.style.removeProperty('--color-primary-foreground');
    html.setAttribute('data-accent', state.accentColor);
  }
  html.setAttribute('data-font-size', String(state.fontSize));
  html.style.setProperty(
    '--font-ar',
    `'${state.arabicFont}', 'Noto Sans Arabic', 'IBM Plex Sans Arabic', Tahoma, system-ui, sans-serif`
  );
  html.style.setProperty(
    '--font-en',
    `'${state.englishFont}', 'IBM Plex Sans Arabic', 'Inter', system-ui, sans-serif`
  );
  try {
    localStorage.setItem('hint-ui-preferences-v2', JSON.stringify(state));
  } catch {
    // ignore storage quota errors
  }
}

function loadInitialPreferences(): {
  language: Language;
  theme: ThemeMode;
  accentColor: AccentColor;
  fontSize: number;
  arabicFont: ArabicFontFamily;
  englishFont: EnglishFontFamily;
} {
  const defaults = {
    language: 'ar' as Language,
    theme: 'light' as ThemeMode,
    accentColor: 'morning-blue' as AccentColor,
    fontSize: 15,
    arabicFont: 'Noto Sans Arabic' as ArabicFontFamily,
    englishFont: 'IBM Plex Sans Arabic' as EnglishFontFamily,
  };
  try {
    const raw = localStorage.getItem('hint-ui-preferences-v2');
    if (raw) {
      const p = JSON.parse(raw);
      return {
        language: p.language === 'en' ? 'en' : 'ar',
        theme: p.theme === 'dark' ? 'dark' : 'light',
        accentColor: p.accentColor || 'morning-blue',
        fontSize: Number(p.fontSize) || 15,
        arabicFont: p.arabicFont || 'Noto Sans Arabic',
        englishFont: p.englishFont || 'IBM Plex Sans Arabic',
      };
    }
  } catch {
    // ignore invalid localStorage
  }
  return defaults;
}

const initPrefs = loadInitialPreferences();
applyDomPreferences(initPrefs);

export const useAppStore = create<AppState>((set, get) => ({
  language: initPrefs.language,
  theme: initPrefs.theme,
  accentColor: initPrefs.accentColor,
  fontSize: initPrefs.fontSize,
  arabicFont: initPrefs.arabicFont,
  englishFont: initPrefs.englishFont,
  autostart: false,
  activeTab: 'translator',
  sidebarCollapsed: (() => {
    try {
      return localStorage.getItem('hint-sidebar-collapsed') === 'true';
    } catch {
      return false;
    }
  })(),
  smartRouting: true,
  codeShield: true,
  pendingTranslatorText: '',
  pendingDictionaryQuery: '',
  typing: {
    enabled: true,
    wordSegmentation: true,
    codeAwareMode: 'auto_pause',
    maxSuggestions: 5,
  },
  history: [],
  glossary: [
    {
      id: 1,
      term: 'Hint',
      preferredTranslation: 'Hint',
      keepAsIs: true,
      caseSensitive: true,
      notes: 'اسم المنتج',
    },
    {
      id: 2,
      term: 'Code Shield',
      preferredTranslation: 'درع الكود',
      keepAsIs: false,
      caseSensitive: false,
    },
  ],
  appRules: [
    { id: 1, processName: 'Code.exe', displayName: 'VS Code', mode: 'code_only', category: 'IDE' },
    { id: 2, processName: 'WindowsTerminal.exe', displayName: 'Windows Terminal', mode: 'block', category: 'Terminal' },
    { id: 3, processName: 'WINWORD.EXE', displayName: 'Microsoft Word', mode: 'allow', category: 'Office' },
    { id: 4, processName: 'chrome.exe', displayName: 'Google Chrome', mode: 'allow', category: 'Browser' },
    { id: 5, processName: 'Notion.exe', displayName: 'Notion', mode: 'allow', category: 'Notes' },
    { id: 6, processName: 'KeePass.exe', displayName: 'KeePass', mode: 'block', category: 'Security' },
  ],
  keybindings: computeConflicts(DEFAULT_KEYBINDINGS),
  activeModelId: null,
  activeModelTier: null,
  cloudApiKey: '',
  cloudEndpoint: '',
  toasts: [],

  setLanguage: (language) => {
    set({ language });
    const s = get();
    applyDomPreferences({
      language,
      theme: s.theme,
      accentColor: s.accentColor,
      fontSize: s.fontSize,
      arabicFont: s.arabicFont,
      englishFont: s.englishFont,
    });
  },
  toggleLanguage: () => {
    const next: Language = get().language === 'ar' ? 'en' : 'ar';
    get().setLanguage(next);
  },
  setTheme: (theme) => {
    set({ theme });
    const s = get();
    applyDomPreferences({
      language: s.language,
      theme,
      accentColor: s.accentColor,
      fontSize: s.fontSize,
      arabicFont: s.arabicFont,
      englishFont: s.englishFont,
    });
  },
  toggleTheme: () => {
    get().setTheme(get().theme === 'dark' ? 'light' : 'dark');
  },
  setAccentColor: (accentColor) => {
    set({ accentColor });
    const s = get();
    applyDomPreferences({
      language: s.language,
      theme: s.theme,
      accentColor,
      fontSize: s.fontSize,
      arabicFont: s.arabicFont,
      englishFont: s.englishFont,
    });
  },
  setFontSize: (fontSize) => {
    set({ fontSize });
    const s = get();
    applyDomPreferences({
      language: s.language,
      theme: s.theme,
      accentColor: s.accentColor,
      fontSize,
      arabicFont: s.arabicFont,
      englishFont: s.englishFont,
    });
  },
  setArabicFont: (arabicFont) => {
    set({ arabicFont });
    const s = get();
    applyDomPreferences({
      language: s.language,
      theme: s.theme,
      accentColor: s.accentColor,
      fontSize: s.fontSize,
      arabicFont,
      englishFont: s.englishFont,
    });
  },
  setEnglishFont: (englishFont) => {
    set({ englishFont });
    const s = get();
    applyDomPreferences({
      language: s.language,
      theme: s.theme,
      accentColor: s.accentColor,
      fontSize: s.fontSize,
      arabicFont: s.arabicFont,
      englishFont,
    });
  },
  setAutostart: (autostart) => set({ autostart }),
  setActiveTab: (activeTab) => set({ activeTab }),
  setSidebarCollapsed: (sidebarCollapsed) => {
    set({ sidebarCollapsed });
    try {
      localStorage.setItem('hint-sidebar-collapsed', String(sidebarCollapsed));
    } catch {
      // ignore
    }
  },
  toggleSidebar: () => {
    get().setSidebarCollapsed(!get().sidebarCollapsed);
  },
  setSmartRouting: (smartRouting) => set({ smartRouting }),
  setActiveModelId: (activeModelId) => set({ activeModelId }),
  setActiveModelTier: (activeModelTier) => set({ activeModelTier }),
  setCodeShield: (codeShield) => set({ codeShield }),
  setPendingTranslatorText: (pendingTranslatorText) => set({ pendingTranslatorText }),
  setPendingDictionaryQuery: (pendingDictionaryQuery) => set({ pendingDictionaryQuery }),
  updateTyping: (patch) => set((s) => ({ typing: { ...s.typing, ...patch } })),
  setHistory: (history) => set({ history }),
  addHistoryItem: (item) => set((s) => ({ history: [item, ...s.history] })),
  toggleHistoryFavorite: (id) =>
    set((s) => ({
      history: s.history.map((h) => (h.id === id ? { ...h, isFavorite: !h.isFavorite } : h)),
    })),
  deleteHistoryItem: (id) =>
    set((s) => ({ history: s.history.filter((h) => h.id !== id) })),
  clearHistory: () => set({ history: [] }),
  setGlossary: (glossary) => set({ glossary }),
  upsertGlossaryEntry: (entry) =>
    set((s) => {
      if (entry.id != null) {
        return {
          glossary: s.glossary.map((g) =>
            g.id === entry.id ? { ...g, ...entry, id: entry.id } : g
          ),
        };
      }
      const nextId = s.glossary.reduce((max, g) => Math.max(max, g.id), 0) + 1;
      return {
        glossary: [{ ...entry, id: nextId }, ...s.glossary],
      };
    }),
  deleteGlossaryEntry: (id) =>
    set((s) => ({ glossary: s.glossary.filter((g) => g.id !== id) })),
  setAppRules: (appRules) => set({ appRules }),
  updateAppRuleMode: (id, mode) =>
    set((s) => ({
      appRules: s.appRules.map((r) => (r.id === id ? { ...r, mode } : r)),
    })),
  setKeybindings: (bindings) => set({ keybindings: computeConflicts(bindings) }),
  updateKeybinding: (action, shortcut) =>
    set((s) => ({
      keybindings: computeConflicts(
        s.keybindings.map((b) => (b.action === action ? { ...b, shortcut } : b))
      ),
    })),
  resetKeybinding: (action) =>
    set((s) => ({
      keybindings: computeConflicts(
        s.keybindings.map((b) =>
          b.action === action ? { ...b, shortcut: b.defaultShortcut } : b
        )
      ),
    })),
  resetAllKeybindings: () =>
    set({ keybindings: computeConflicts(DEFAULT_KEYBINDINGS) }),
  setCloudConfig: (cloudApiKey, cloudEndpoint) => set({ cloudApiKey, cloudEndpoint }),
  pushToast: (message, type = 'info') => {
    const id = `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    set((s) => ({ toasts: [...s.toasts.slice(-3), { id, message, type }] }));
    setTimeout(() => {
      get().dismissToast(id);
    }, 3000);
  },
  dismissToast: (id) =>
    set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
}));

export function initDomPreferences() {
  const s = useAppStore.getState();
  applyDomPreferences({
    language: s.language,
    theme: s.theme,
    accentColor: s.accentColor,
    fontSize: s.fontSize,
    arabicFont: s.arabicFont,
    englishFont: s.englishFont,
  });
}
