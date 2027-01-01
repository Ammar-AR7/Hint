import { create } from 'zustand';
import {
  DEFAULT_DARK_PALETTE,
  DEFAULT_LIGHT_PALETTE,
  DEFAULT_SWATCHES,
  THEME_PRESETS,
  deriveHoverAccent,
  getAccessibleTextOnBg,
  hexToRgba,
  normalizeHex6,
  type CustomColorPalette,
} from '@/core/theme/palette';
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
  SavedCustomTheme,
  ShortcutAction,
  ThemeMode,
  ToastItem,
  TypingSettings,
} from '@/types';

const PREFS_STORAGE_KEY = 'hint-ui-preferences-v3';
const LEGACY_PREFS_KEY = 'hint-ui-preferences-v2';

interface PersistedPreferences {
  language: Language;
  theme: ThemeMode;
  accentColor: AccentColor;
  fontSize: number;
  arabicFont: ArabicFontFamily;
  englishFont: EnglishFontFamily;
  lightPalette: CustomColorPalette;
  darkPalette: CustomColorPalette;
  swatches: string[];
  savedThemes: SavedCustomTheme[];
}

interface AppState {
  language: Language;
  theme: ThemeMode;
  accentColor: AccentColor;
  fontSize: number;
  arabicFont: ArabicFontFamily;
  englishFont: EnglishFontFamily;
  lightPalette: CustomColorPalette;
  darkPalette: CustomColorPalette;
  swatches: string[];
  savedThemes: SavedCustomTheme[];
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
  setPaletteElement: (
    mode: ThemeMode,
    element: keyof CustomColorPalette,
    hex: string
  ) => void;
  applyThemePreset: (mode: ThemeMode, presetId: string) => void;
  resetPalette: (mode: ThemeMode | 'both') => void;
  saveCurrentTheme: (name: string, mode: ThemeMode) => void;
  applySavedTheme: (id: string) => void;
  deleteSavedTheme: (id: string) => void;
  addSwatch: (hex: string) => boolean;
  removeSwatch: (hex: string) => void;
  resetSwatches: () => void;
  syncPreferencesFromStorage: () => void;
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
  clearHistory: (filter?: 'all' | 'favorites' | HistoryItem['source']) => void;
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

function isTauriEnv(): boolean {
  return (
    typeof window !== 'undefined' &&
    ('__TAURI_INTERNALS__' in window || '__TAURI__' in window)
  );
}

function isTransparentOverlayWindow(): boolean {
  if (typeof document === 'undefined') return false;
  return (
    document.documentElement.getAttribute('data-transparent-window') === 'true' ||
    document.documentElement.classList.contains('hint-overlay')
  );
}

function sanitizePalette(
  raw: Partial<CustomColorPalette> | undefined,
  fallback: CustomColorPalette
): CustomColorPalette {
  if (!raw || typeof raw !== 'object') return { ...fallback };
  return {
    canvasBg: normalizeHex6(raw.canvasBg ?? '') ?? fallback.canvasBg,
    cardBg: normalizeHex6(raw.cardBg ?? '') ?? fallback.cardBg,
    cardBorder: normalizeHex6(raw.cardBorder ?? '') ?? fallback.cardBorder,
    titleColor: normalizeHex6(raw.titleColor ?? '') ?? fallback.titleColor,
    mutedColor: normalizeHex6(raw.mutedColor ?? '') ?? fallback.mutedColor,
    primaryAccent: normalizeHex6(raw.primaryAccent ?? '') ?? fallback.primaryAccent,
  };
}

function broadcastPreferencesUpdated() {
  if (!isTauriEnv()) return;
  void import('@tauri-apps/api/event')
    .then(({ emit }) => emit('hint://preferences-updated', { ts: Date.now() }))
    .catch(() => {
      // ignore broadcast errors in browser preview
    });
}

function applyDomPreferences(prefs: PersistedPreferences, broadcast = false) {
  if (typeof document === 'undefined') return;
  const html = document.documentElement;
  const isDark = prefs.theme === 'dark';
  const active = isDark ? prefs.darkPalette : prefs.lightPalette;
  const overlay = isTransparentOverlayWindow();

  html.lang = prefs.language;
  html.dir = prefs.language === 'ar' ? 'rtl' : 'ltr';
  html.classList.toggle('dark', isDark);
  html.classList.toggle('light', !isDark);
  html.setAttribute('data-font-size', String(prefs.fontSize));
  html.removeAttribute('data-accent');

  // Apply ALL 6 palette tokens independently for the active mode (Light or Dark)
  if (!overlay) {
    html.style.setProperty('--bg-canvas', active.canvasBg);
    html.style.setProperty('--background', active.canvasBg);
    html.style.setProperty('--morning-paper', active.canvasBg);
  }
  html.style.setProperty('--bg-surface', active.cardBg);
  html.style.setProperty('--surface-card', active.cardBg);

  html.style.setProperty('--border-subtle', active.cardBorder);
  html.style.setProperty('--surface-border', active.cardBorder);
  html.style.setProperty('--paper-border', active.cardBorder);

  html.style.setProperty('--text-primary', active.titleColor);
  html.style.setProperty('--foreground', active.titleColor);
  html.style.setProperty('--color-title', active.titleColor);
  html.style.setProperty('--calm-charcoal', active.titleColor);

  html.style.setProperty('--text-muted', active.mutedColor);
  html.style.setProperty('--muted-text', active.mutedColor);
  html.style.setProperty('--color-muted', active.mutedColor);

  const accent = active.primaryAccent;
  html.style.setProperty('--brand-primary', accent);
  html.style.setProperty('--primary-color', accent);
  html.style.setProperty('--color-primary', accent);
  html.style.setProperty('--morning-blue', accent);
  html.style.setProperty('--primary-hover', deriveHoverAccent(accent, isDark));
  html.style.setProperty('--primary-soft', hexToRgba(accent, isDark ? 0.2 : 0.12));
  html.style.setProperty('--color-primary-foreground', getAccessibleTextOnBg(accent));

  html.style.setProperty(
    '--font-ar',
    `'${prefs.arabicFont}', 'Noto Sans Arabic', 'IBM Plex Sans Arabic', Tahoma, system-ui, sans-serif`
  );
  html.style.setProperty(
    '--font-en',
    `'${prefs.englishFont}', 'IBM Plex Sans Arabic', 'Inter', system-ui, sans-serif`
  );

  if (broadcast) {
    try {
      localStorage.setItem(PREFS_STORAGE_KEY, JSON.stringify(prefs));
    } catch {
      // ignore storage quota errors
    }
    broadcastPreferencesUpdated();
  }
}

function loadInitialPreferences(): PersistedPreferences {
  const defaults: PersistedPreferences = {
    language: 'ar',
    theme: 'light',
    accentColor: 'morning-blue',
    fontSize: 15,
    arabicFont: 'Noto Sans Arabic',
    englishFont: 'IBM Plex Sans Arabic',
    lightPalette: { ...DEFAULT_LIGHT_PALETTE },
    darkPalette: { ...DEFAULT_DARK_PALETTE },
    swatches: [...DEFAULT_SWATCHES],
    savedThemes: [],
  };

  try {
    const rawV3 = localStorage.getItem(PREFS_STORAGE_KEY);
    if (rawV3) {
      const p = JSON.parse(rawV3);
      return {
        language: p.language === 'en' ? 'en' : 'ar',
        theme: p.theme === 'dark' ? 'dark' : 'light',
        accentColor: p.accentColor || 'morning-blue',
        fontSize: Math.min(18, Math.max(13, Number(p.fontSize) || 15)),
        arabicFont: p.arabicFont || 'Noto Sans Arabic',
        englishFont: p.englishFont || 'IBM Plex Sans Arabic',
        lightPalette: sanitizePalette(p.lightPalette, DEFAULT_LIGHT_PALETTE),
        darkPalette: sanitizePalette(p.darkPalette, DEFAULT_DARK_PALETTE),
        swatches: Array.isArray(p.swatches)
          ? p.swatches
              .map((h: unknown) => normalizeHex6(typeof h === 'string' ? h : ''))
              .filter((h: string | null): h is string => Boolean(h))
              .slice(0, 24)
          : [...DEFAULT_SWATCHES],
        savedThemes: Array.isArray(p.savedThemes)
          ? p.savedThemes
              .filter(
                (item: unknown): item is SavedCustomTheme =>
                  Boolean(item) &&
                  typeof item === 'object' &&
                  typeof (item as SavedCustomTheme).id === 'string' &&
                  typeof (item as SavedCustomTheme).name === 'string'
              )
              .map((item: SavedCustomTheme) => {
                const mode: ThemeMode = item.mode === 'dark' ? 'dark' : 'light';
                const fb = mode === 'dark' ? DEFAULT_DARK_PALETTE : DEFAULT_LIGHT_PALETTE;
                return {
                  id: item.id,
                  name: item.name.trim() || 'Custom Theme',
                  mode,
                  palette: sanitizePalette(item.palette, fb),
                  createdAt: Number(item.createdAt) || Date.now(),
                };
              })
              .slice(0, 24)
          : [],
      };
    }

    // Seamless migration from v2
    const rawV2 = localStorage.getItem(LEGACY_PREFS_KEY);
    if (rawV2) {
      const p = JSON.parse(rawV2);
      const migrated: PersistedPreferences = {
        ...defaults,
        language: p.language === 'en' ? 'en' : 'ar',
        theme: p.theme === 'dark' ? 'dark' : 'light',
        accentColor: p.accentColor || 'morning-blue',
        fontSize: Math.min(18, Math.max(13, Number(p.fontSize) || 15)),
        arabicFont: p.arabicFont || 'Noto Sans Arabic',
        englishFont: p.englishFont || 'IBM Plex Sans Arabic',
      };
      if (typeof p.accentColor === 'string') {
        const hex = normalizeHex6(p.accentColor);
        const preset = THEME_PRESETS.find((pr) => pr.id === p.accentColor);
        if (preset) {
          migrated.lightPalette = { ...preset.light };
          migrated.darkPalette = { ...preset.dark };
        } else if (hex) {
          migrated.lightPalette.primaryAccent = hex;
          migrated.darkPalette.primaryAccent = hex;
        }
      }
      return migrated;
    }
  } catch {
    // ignore invalid localStorage
  }
  return defaults;
}

function snapshotPrefs(state: AppState): PersistedPreferences {
  return {
    language: state.language,
    theme: state.theme,
    accentColor: state.accentColor,
    fontSize: state.fontSize,
    arabicFont: state.arabicFont,
    englishFont: state.englishFont,
    lightPalette: state.lightPalette,
    darkPalette: state.darkPalette,
    swatches: state.swatches,
    savedThemes: state.savedThemes,
  };
}

const initPrefs = loadInitialPreferences();
applyDomPreferences(initPrefs, false);

export const useAppStore = create<AppState>((set, get) => ({
  language: initPrefs.language,
  theme: initPrefs.theme,
  accentColor: initPrefs.accentColor,
  fontSize: initPrefs.fontSize,
  arabicFont: initPrefs.arabicFont,
  englishFont: initPrefs.englishFont,
  lightPalette: initPrefs.lightPalette,
  darkPalette: initPrefs.darkPalette,
  swatches: initPrefs.swatches,
  savedThemes: initPrefs.savedThemes,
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
    applyDomPreferences(snapshotPrefs(get()), true);
  },
  toggleLanguage: () => {
    const next: Language = get().language === 'ar' ? 'en' : 'ar';
    get().setLanguage(next);
  },
  setTheme: (theme) => {
    set({ theme });
    applyDomPreferences(snapshotPrefs(get()), true);
  },
  toggleTheme: () => {
    get().setTheme(get().theme === 'dark' ? 'light' : 'dark');
  },
  setAccentColor: (accentColor) => {
    const s = get();
    const preset = THEME_PRESETS.find((p) => p.id === accentColor);
    const hex = normalizeHex6(accentColor);
    if (preset) {
      set({
        accentColor,
        lightPalette: { ...preset.light },
        darkPalette: { ...preset.dark },
      });
    } else if (hex) {
      const nextSwatches = s.swatches.includes(hex)
        ? s.swatches
        : [hex, ...s.swatches].slice(0, 16);
      set({
        accentColor: hex,
        lightPalette:
          s.theme === 'light'
            ? { ...s.lightPalette, primaryAccent: hex }
            : s.lightPalette,
        darkPalette:
          s.theme === 'dark'
            ? { ...s.darkPalette, primaryAccent: hex }
            : s.darkPalette,
        swatches: nextSwatches,
      });
    } else {
      set({ accentColor });
    }
    applyDomPreferences(snapshotPrefs(get()), true);
  },
  setPaletteElement: (mode, element, hex) => {
    const clean = normalizeHex6(hex);
    if (!clean) return;
    const s = get();
    const nextSwatches =
      element === 'primaryAccent' && !s.swatches.includes(clean)
        ? [clean, ...s.swatches].slice(0, 16)
        : s.swatches;
    if (mode === 'dark') {
      set({
        theme: 'dark',
        darkPalette: { ...s.darkPalette, [element]: clean },
        swatches: nextSwatches,
        ...(element === 'primaryAccent' ? { accentColor: clean } : {}),
      });
    } else {
      set({
        theme: 'light',
        lightPalette: { ...s.lightPalette, [element]: clean },
        swatches: nextSwatches,
        ...(element === 'primaryAccent' ? { accentColor: clean } : {}),
      });
    }
    applyDomPreferences(snapshotPrefs(get()), true);
  },
  applyThemePreset: (mode, presetId) => {
    const preset = THEME_PRESETS.find((p) => p.id === presetId) ?? THEME_PRESETS[0];
    if (mode === 'dark') {
      set({
        theme: 'dark',
        accentColor: preset.id,
        darkPalette: { ...preset.dark },
      });
    } else {
      set({
        theme: 'light',
        accentColor: preset.id,
        lightPalette: { ...preset.light },
      });
    }
    applyDomPreferences(snapshotPrefs(get()), true);
  },
  resetPalette: (mode) => {
    if (mode === 'light') {
      set({
        lightPalette: { ...DEFAULT_LIGHT_PALETTE },
        accentColor: 'morning-blue',
      });
    } else if (mode === 'dark') {
      set({
        darkPalette: { ...DEFAULT_DARK_PALETTE },
        accentColor: 'morning-blue',
      });
    } else {
      set({
        lightPalette: { ...DEFAULT_LIGHT_PALETTE },
        darkPalette: { ...DEFAULT_DARK_PALETTE },
        accentColor: 'morning-blue',
      });
    }
    applyDomPreferences(snapshotPrefs(get()), true);
  },
  saveCurrentTheme: (name, mode) => {
    const s = get();
    const fallbackName = s.language === 'ar' ? 'ثيم مخصص' : 'Custom Theme';
    const cleanName = name.trim() || fallbackName;
    const palette = mode === 'dark' ? { ...s.darkPalette } : { ...s.lightPalette };
    const id = `custom-${Date.now()}`;
    const entry: SavedCustomTheme = {
      id,
      name: cleanName,
      mode,
      palette,
      createdAt: Date.now(),
    };
    set({
      savedThemes: [entry, ...s.savedThemes].slice(0, 24),
      accentColor: id,
    });
    applyDomPreferences(snapshotPrefs(get()), true);
  },
  applySavedTheme: (id) => {
    const s = get();
    const found = s.savedThemes.find((t) => t.id === id);
    if (!found) return;
    if (found.mode === 'dark') {
      set({
        theme: 'dark',
        accentColor: found.id,
        darkPalette: { ...found.palette },
      });
    } else {
      set({
        theme: 'light',
        accentColor: found.id,
        lightPalette: { ...found.palette },
      });
    }
    applyDomPreferences(snapshotPrefs(get()), true);
  },
  deleteSavedTheme: (id) => {
    const s = get();
    set({
      savedThemes: s.savedThemes.filter((t) => t.id !== id),
      ...(s.accentColor === id ? { accentColor: 'custom' } : {}),
    });
    applyDomPreferences(snapshotPrefs(get()), true);
  },
  addSwatch: (hex) => {
    const clean = normalizeHex6(hex);
    if (!clean) return false;
    const s = get();
    if (s.swatches.some((sw) => sw.toUpperCase() === clean.toUpperCase())) {
      return false;
    }
    set({ swatches: [clean, ...s.swatches].slice(0, 24) });
    applyDomPreferences(snapshotPrefs(get()), true);
    return true;
  },
  removeSwatch: (hex) => {
    const target = hex.toUpperCase();
    set((s) => ({
      swatches: s.swatches.filter((sw) => sw.toUpperCase() !== target),
    }));
    applyDomPreferences(snapshotPrefs(get()), true);
  },
  resetSwatches: () => {
    set({ swatches: [...DEFAULT_SWATCHES] });
    applyDomPreferences(snapshotPrefs(get()), true);
  },
  syncPreferencesFromStorage: () => {
    const loaded = loadInitialPreferences();
    set({
      language: loaded.language,
      theme: loaded.theme,
      accentColor: loaded.accentColor,
      fontSize: loaded.fontSize,
      arabicFont: loaded.arabicFont,
      englishFont: loaded.englishFont,
      lightPalette: loaded.lightPalette,
      darkPalette: loaded.darkPalette,
      swatches: loaded.swatches,
      savedThemes: loaded.savedThemes,
    });
    applyDomPreferences(loaded, false);
  },
  setFontSize: (fontSize) => {
    set({ fontSize: Math.min(18, Math.max(13, fontSize)) });
    applyDomPreferences(snapshotPrefs(get()), true);
  },
  setArabicFont: (arabicFont) => {
    set({ arabicFont });
    applyDomPreferences(snapshotPrefs(get()), true);
  },
  setEnglishFont: (englishFont) => {
    set({ englishFont });
    applyDomPreferences(snapshotPrefs(get()), true);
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
  clearHistory: (filter = 'all') =>
    set((s) => {
      if (filter === 'favorites') {
        return { history: s.history.filter((h) => !h.isFavorite) };
      }
      if (filter === 'popup' || filter === 'pane' || filter === 'ocr' || filter === 'doc') {
        return { history: s.history.filter((h) => h.source !== filter) };
      }
      return { history: [] };
    }),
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
  applyDomPreferences(snapshotPrefs(useAppStore.getState()), false);
}
