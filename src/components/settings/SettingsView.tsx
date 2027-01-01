import React, { useEffect, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  BookMarked,
  Compass,
  Keyboard,
  Moon,
  Palette,
  Plus,
  RotateCcw,
  Sparkles,
  Sun,
  Trash2,
  X,
} from 'lucide-react';
import { Badge, Button, Card, ColorPickerPopover, EmptyState, Input, Switch, cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import {
  THEME_PRESETS,
  getPaletteContrastReport,
  normalizeHex6,
  type CustomColorPalette,
} from '@/core/theme/palette';
import {
  clearLearnedTyping,
  deleteGlossaryBackend,
  getAppStatus,
  getLearnedTypingStats,
  getTypingDiagnostics,
  isTauriRuntime,
  listKeybindings,
  saveKeybinding,
  saveKeybindingDetailed,
  setAppSetting,
  syncGlossary,
  upsertAppRuleBackend,
} from '@/hooks/useHintIpc';
import type {
  AppRuleMode,
  ArabicFontFamily,
  CodeAwareMode,
  EnglishFontFamily,
  ShortcutAction,
  TypingDiagnostics,
} from '@/types';

type SettingsTab = 'general' | 'shortcuts' | 'typing' | 'glossary';

const PALETTE_FIELDS: Array<{
  key: keyof CustomColorPalette;
  cssVar:
    | '--bg-canvas'
    | '--bg-surface'
    | '--border-subtle'
    | '--text-primary'
    | '--text-muted'
    | '--brand-primary';
  labelAr: string;
  labelEn: string;
}> = [
  { key: 'canvasBg', cssVar: '--bg-canvas', labelAr: 'خلفية التطبيق', labelEn: 'App Background' },
  { key: 'cardBg', cssVar: '--bg-surface', labelAr: 'خلفية البطاقات', labelEn: 'Card Surface' },
  { key: 'cardBorder', cssVar: '--border-subtle', labelAr: 'حدود البطاقات', labelEn: 'Card Borders' },
  { key: 'titleColor', cssVar: '--text-primary', labelAr: 'العناوين والنص الرئيسي', labelEn: 'Headings & Text' },
  { key: 'mutedColor', cssVar: '--text-muted', labelAr: 'النص الثانوي', labelEn: 'Muted Text' },
  { key: 'primaryAccent', cssVar: '--brand-primary', labelAr: 'اللون الرئيسي', labelEn: 'Primary Accent' },
];

const ARABIC_FONTS: Array<{ id: ArabicFontFamily; label: string }> = [
  { id: 'Noto Sans Arabic', label: 'Noto Sans Arabic (الافتراضي للنصوص والترجمة)' },
  { id: 'IBM Plex Sans Arabic', label: 'IBM Plex Sans Arabic (الافتراضي للعناوين والواجهة)' },
  { id: 'Cairo', label: 'Cairo (القاهرة)' },
  { id: 'Tajawal', label: 'Tajawal (تجول)' },
  { id: 'Segoe UI', label: 'Segoe UI (ويندوز)' },
  { id: 'Tahoma', label: 'Tahoma' },
];

const ENGLISH_FONTS: Array<{ id: EnglishFontFamily; label: string }> = [
  { id: 'IBM Plex Sans Arabic', label: 'IBM Plex Sans (Official UI)' },
  { id: 'Inter', label: 'Inter (Modern & Clean)' },
  { id: 'Plus Jakarta Sans', label: 'Plus Jakarta Sans' },
  { id: 'Segoe UI', label: 'Segoe UI (Windows Native)' },
  { id: 'Roboto', label: 'Roboto' },
  { id: 'JetBrains Mono', label: 'JetBrains Mono (Code & Phonetics)' },
  { id: 'system-ui', label: 'System Default' },
];

export const SettingsView: React.FC = () => {
  const {
    language,
    theme,
    accentColor,
    fontSize,
    arabicFont,
    englishFont,
    lightPalette,
    darkPalette,
    swatches,
    savedThemes,
    autostart,
    keybindings,
    typing,
    appRules,
    glossary,
    setLanguage,
    setTheme,
    setPaletteElement,
    applyThemePreset,
    resetPalette,
    saveCurrentTheme,
    applySavedTheme,
    deleteSavedTheme,
    addSwatch,
    removeSwatch,
    resetSwatches,
    setFontSize,
    setArabicFont,
    setEnglishFont,
    setAutostart,
    setKeybindings,
    updateKeybinding,
    resetKeybinding,
    resetAllKeybindings,
    updateTyping,
    updateAppRuleMode,
    upsertGlossaryEntry,
    deleteGlossaryEntry,
    pushToast,
  } = useAppStore();

  const t = getTranslations(language);
  const [tab, setTab] = useState<SettingsTab>('general');
  const [capturingAction, setCapturingAction] = useState<ShortcutAction | null>(null);
  const [diagnostics, setDiagnostics] = useState<TypingDiagnostics | null>(null);
  const [learnedStats, setLearnedStats] = useState<{ words: number; pairs: number } | null>(null);
  const [typingAcceptKey, setTypingAcceptKey] = useState('Tab');
  const [typingNavMode, setTypingNavMode] = useState('Alt+Arrows');
  const [editMode, setEditMode] = useState<'light' | 'dark'>(theme);
  const activeEditPalette = editMode === 'dark' ? darkPalette : lightPalette;
  const contrastReport = getPaletteContrastReport(activeEditPalette);
  const [hexDraft, setHexDraft] = useState(activeEditPalette.primaryAccent);
  const [themeNameDraft, setThemeNameDraft] = useState('');

  useEffect(() => {
    setEditMode(theme);
  }, [theme]);

  useEffect(() => {
    setHexDraft(activeEditPalette.primaryAccent);
  }, [activeEditPalette.primaryAccent]);

  useEffect(() => {
    listKeybindings().then((bindings) => {
      if (bindings && bindings.length > 0) {
        setKeybindings(bindings);
      }
    });
    void getAppStatus().then((st) => {
      if (!st) return;
      if (st.typing_accept_key) setTypingAcceptKey(st.typing_accept_key);
      if (st.typing_nav_mode) setTypingNavMode(st.typing_nav_mode);
    });
  }, [setKeybindings]);

  useEffect(() => {
    if (tab !== 'typing') return;
    let cancelled = false;
    const poll = async () => {
      const [res, learned] = await Promise.all([
        getTypingDiagnostics(),
        getLearnedTypingStats(),
      ]);
      if (!cancelled) {
        setDiagnostics(res);
        setLearnedStats(learned);
      }
    };
    void poll();
    const timer = window.setInterval(() => void poll(), 1500);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [tab]);

  // Glossary form state
  const [term, setTerm] = useState('');
  const [preferred, setPreferred] = useState('');
  const [keepAsIs, setKeepAsIs] = useState(false);
  const [caseSensitive, setCaseSensitive] = useState(false);

  const tabs: Array<{ id: SettingsTab; icon: React.FC<{ className?: string }>; label: string }> = [
    { id: 'general', icon: Palette, label: t.settings.tabs.general },
    { id: 'shortcuts', icon: Keyboard, label: t.settings.tabs.shortcuts },
    { id: 'typing', icon: Sparkles, label: t.settings.tabs.typing },
    { id: 'glossary', icon: BookMarked, label: t.settings.tabs.glossary },
  ];

  const commitShortcut = async (action: ShortcutAction, combo: string) => {
    updateKeybinding(action, combo);
    const res = await saveKeybindingDetailed(action, combo);
    setCapturingAction(null);
    if (!res.ok) {
      pushToast(res.error || combo, 'error');
    } else if (res.note) {
      pushToast(`${combo} — ${res.note}`, 'warning');
    } else {
      pushToast(combo, 'success');
    }
  };

  const handleShortcutKeyDown = (e: React.KeyboardEvent, action: ShortcutAction) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') {
      setCapturingAction(null);
      return;
    }
    if (['Control', 'Alt', 'Shift', 'Meta'].includes(e.key)) return;
    const parts: string[] = [];
    if (e.ctrlKey) parts.push('Ctrl');
    if (e.altKey) parts.push('Alt');
    if (e.shiftKey) parts.push('Shift');
    const keyLabel = e.key === ' ' ? 'Space' : e.key.length === 1 ? e.key.toUpperCase() : e.key;
    parts.push(keyLabel);
    void commitShortcut(action, parts.join('+'));
  };

  const handleShortcutMouseDown = (e: React.MouseEvent, action: ShortcutAction) => {
    if (capturingAction !== action) return;
    // Require at least one modifier key so normal click starts/cancels capture safely
    if (!e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) return;
    e.preventDefault();
    e.stopPropagation();
    const parts: string[] = [];
    if (e.ctrlKey) parts.push('Ctrl');
    if (e.altKey) parts.push('Alt');
    if (e.shiftKey) parts.push('Shift');
    if (e.metaKey) parts.push('Win');
    const btnName =
      e.button === 2 ? 'RightClick' : e.button === 1 ? 'MiddleClick' : 'LeftClick';
    parts.push(btnName);
    void commitShortcut(action, parts.join('+'));
  };

  const handleAddGlossary = (e: React.FormEvent) => {
    e.preventDefault();
    const cleanTerm = term.trim();
    if (!cleanTerm) return;
    upsertGlossaryEntry({
      term: cleanTerm,
      preferredTranslation: keepAsIs ? cleanTerm : preferred.trim() || cleanTerm,
      keepAsIs,
      caseSensitive,
    });
    syncGlossary(useAppStore.getState().glossary);
    setTerm('');
    setPreferred('');
    setKeepAsIs(false);
    setCaseSensitive(false);
    pushToast(cleanTerm, 'success');
  };

  return (
    <div className="space-y-4">
      <div>
        <h2 className="text-xl font-extrabold">{t.settings.title}</h2>
        <p className="text-xs text-[var(--muted-text,#52606D)] mt-0.5">
          {t.settings.subtitle}
        </p>
      </div>

      {/* Internal Tabs */}
      <div className="flex flex-wrap gap-1.5 p-1.5 rounded-2xl border border-[var(--surface-border,#E5E0D5)] bg-[var(--surface-card,#FFFFFF)]">
        {tabs.map(({ id, icon: Icon, label }) => (
          <button
            key={id}
            type="button"
            onClick={() => setTab(id)}
            className={cn(
              'flex items-center gap-2 px-3.5 py-2 rounded-xl text-xs font-semibold transition-all',
              tab === id
                ? 'bg-[var(--primary-color)] text-[var(--color-primary-foreground)] shadow-sm'
                : 'text-[var(--muted-text,#52606D)] hover:bg-slate-500/10'
            )}
          >
            <Icon className="w-3.5 h-3.5" />
            <span>{label}</span>
          </button>
        ))}
      </div>

      {/* TAB 1: General & Appearance */}
      {tab === 'general' && (
        <div className="space-y-4">
          <Card className="p-5 space-y-5">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h3 className="text-sm font-bold">{t.settings.general.language}</h3>
                <p className="text-xs text-[var(--muted-text,#52606D)]">
                  {t.settings.general.languageDesc}
                </p>
              </div>
              <div className="flex gap-1.5">
                <Button
                  size="sm"
                  variant={language === 'ar' ? 'primary' : 'outline'}
                  onClick={() => {
                    setLanguage('ar');
                    void setAppSetting('locale', 'ar');
                  }}
                >
                  العربية (RTL)
                </Button>
                <Button
                  size="sm"
                  variant={language === 'en' ? 'primary' : 'outline'}
                  onClick={() => {
                    setLanguage('en');
                    void setAppSetting('locale', 'en');
                  }}
                >
                  English (LTR)
                </Button>
              </div>
            </div>

            <div className="border-t border-[var(--surface-border,#E5E0D5)] pt-4 flex flex-wrap items-center justify-between gap-3">
              <div>
                <h3 className="text-sm font-bold">{t.settings.general.theme}</h3>
                <p className="text-xs text-[var(--muted-text,#52606D)]">
                  {t.settings.general.themeDesc}
                </p>
              </div>
              <div className="flex gap-1.5">
                <Button
                  size="sm"
                  variant={theme === 'light' ? 'primary' : 'outline'}
                  onClick={() => setTheme('light')}
                >
                  {t.sidebar.lightMode}
                </Button>
                <Button
                  size="sm"
                  variant={theme === 'dark' ? 'primary' : 'outline'}
                  onClick={() => setTheme('dark')}
                >
                  {t.sidebar.darkMode}
                </Button>
              </div>
            </div>

            {/* Independent Light & Dark Color Customization Studio (NetLock-inspired) */}
            <div className="border-t border-[var(--border-subtle)] pt-4 space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <h3 className="text-sm font-bold">
                    {language === 'ar'
                      ? 'استوديو تخصيص الألوان (الوضع الفاتح والداكن)'
                      : 'Color Customization Studio (Light & Dark)'}
                  </h3>
                  <p className="text-xs text-[var(--text-muted)]">
                    {language === 'ar'
                      ? 'خصّص الخلفية، البطاقات، الحدود، العناوين، والنص الثانوي بشكل مستقل لكل وضع مع معاينة فورية.'
                      : 'Customize background, cards, borders, headings, muted text, and accent independently for each mode.'}
                  </p>
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  <Badge
                    variant={
                      contrastReport.grade === 'AAA' || contrastReport.grade === 'AA'
                        ? 'success'
                        : 'warning'
                    }
                  >
                    {language === 'ar' ? 'التباين' : 'Contrast'}: {contrastReport.grade} (
                    {contrastReport.titleRatio}:1)
                  </Badge>
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => {
                      resetPalette(editMode);
                      pushToast(
                        language === 'ar'
                          ? editMode === 'dark'
                            ? 'تمت إعادة تعيين ألوان الوضع الداكن'
                            : 'تمت إعادة تعيين ألوان الوضع الفاتح'
                          : `Reset ${editMode} palette`,
                        'info'
                      );
                    }}
                  >
                    <RotateCcw className="w-3 h-3" />
                    {language === 'ar' ? 'إعادة الوضع الحالي' : 'Reset mode'}
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => {
                      resetPalette('both');
                      pushToast(
                        language === 'ar' ? 'تمت استعادة جميع الألوان الافتراضية' : 'Reset all colors',
                        'info'
                      );
                    }}
                  >
                    {language === 'ar' ? 'إعادة الكل' : 'Reset all'}
                  </Button>
                </div>
              </div>

              {/* Mode Selector (Live Preview) */}
              <div className="grid grid-cols-2 gap-2 p-1 rounded-2xl border border-[var(--border-subtle)] bg-slate-500/5 max-w-md">
                <button
                  type="button"
                  onClick={() => {
                    setEditMode('light');
                    setTheme('light');
                  }}
                  className={cn(
                    'flex items-center justify-center gap-2 py-2 rounded-xl text-xs font-bold transition-all',
                    editMode === 'light'
                      ? 'bg-[var(--brand-primary)] text-[var(--color-primary-foreground)] shadow-sm'
                      : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                  )}
                >
                  <Sun className="w-3.5 h-3.5" />
                  <span>{language === 'ar' ? 'تخصيص الوضع الفاتح' : 'Customize Light Mode'}</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setEditMode('dark');
                    setTheme('dark');
                  }}
                  className={cn(
                    'flex items-center justify-center gap-2 py-2 rounded-xl text-xs font-bold transition-all',
                    editMode === 'dark'
                      ? 'bg-[var(--brand-primary)] text-[var(--color-primary-foreground)] shadow-sm'
                      : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                  )}
                >
                  <Moon className="w-3.5 h-3.5" />
                  <span>{language === 'ar' ? 'تخصيص الوضع الداكن' : 'Customize Dark Mode'}</span>
                </button>
              </div>

              {/* 6 Theme Presets */}
              <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-6 gap-2">
                {THEME_PRESETS.map((preset) => {
                  const previewAccent = editMode === 'dark' ? preset.dark.primaryAccent : preset.light.primaryAccent;
                  const active = accentColor === preset.id;
                  return (
                    <button
                      key={preset.id}
                      type="button"
                      onClick={() => applyThemePreset(editMode, preset.id)}
                      className={cn(
                        'inline-flex items-center gap-2 px-3 py-2 rounded-xl border text-xs font-semibold transition-all',
                        active
                          ? 'border-[var(--brand-primary)] bg-[var(--primary-soft)]'
                          : 'border-[var(--border-subtle)] hover:bg-slate-500/5'
                      )}
                    >
                      <span
                        className="w-3.5 h-3.5 rounded-full shrink-0 border border-slate-400/30"
                        style={{ backgroundColor: previewAccent }}
                      />
                      <span className="truncate">
                        {language === 'ar' ? preset.nameAr : preset.nameEn}
                      </span>
                    </button>
                  );
                })}
              </div>

              {/* All 6 Independent Color Pickers */}
              <div className="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-6 gap-2.5">
                {PALETTE_FIELDS.map((field) => {
                  const currentHex = activeEditPalette[field.key];
                  return (
                    <div
                      key={`${editMode}-${field.key}`}
                      className="flex flex-col items-center gap-2 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 p-3 text-center"
                    >
                      <ColorPickerPopover
                        color={currentHex}
                        cssVarPreview={field.cssVar}
                        swatches={swatches}
                        label={language === 'ar' ? field.labelAr : field.labelEn}
                        onChangeComplete={(hex) => {
                          setPaletteElement(editMode, field.key, hex);
                          pushToast(
                            `${language === 'ar' ? field.labelAr : field.labelEn}: ${hex}`,
                            'success'
                          );
                        }}
                      />
                      <span className="text-[11px] font-bold leading-tight">
                        {language === 'ar' ? field.labelAr : field.labelEn}
                      </span>
                      <span dir="ltr" className="text-[10px] font-mono text-[var(--text-muted)] uppercase">
                        {currentHex}
                      </span>
                    </div>
                  );
                })}
              </div>

              {/* Saved Custom Themes (Save / Apply / Delete) */}
              <div className="rounded-2xl border border-[var(--border-subtle)] bg-slate-500/5 p-3.5 space-y-3">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <h4 className="text-xs font-bold">
                      {language === 'ar' ? 'ثيماتي وألواني المحفوظة' : 'My Saved Themes'}
                    </h4>
                    <p className="text-[11px] text-[var(--text-muted)]">
                      {language === 'ar'
                        ? 'احفظ تناسق الألوان الحالي باسم مخصص للعودة إليه في أي وقت أو احذف الثيمات القديمة.'
                        : 'Save your current color palette by name to switch back anytime, or delete old themes.'}
                    </p>
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  <div className="flex-1 min-w-[200px]">
                    <Input
                      value={themeNameDraft}
                      onChange={(e) => setThemeNameDraft(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') {
                          e.preventDefault();
                          saveCurrentTheme(themeNameDraft, editMode);
                          pushToast(
                            language === 'ar' ? 'تم حفظ الثيم الجديد' : 'Custom theme saved',
                            'success'
                          );
                          setThemeNameDraft('');
                        }
                      }}
                      placeholder={
                        language === 'ar'
                          ? 'اسم الثيم الجديد (مثلاً: فيروزي مسائي)'
                          : 'New theme name (e.g. Evening Teal)'
                      }
                      className="h-9 text-xs"
                    />
                  </div>
                  <Button
                    size="sm"
                    onClick={() => {
                      saveCurrentTheme(themeNameDraft, editMode);
                      pushToast(
                        language === 'ar' ? 'تم حفظ الثيم الجديد' : 'Custom theme saved',
                        'success'
                      );
                      setThemeNameDraft('');
                    }}
                  >
                    <Plus className="w-3.5 h-3.5" />
                    {language === 'ar' ? 'حفظ الألوان الحالية' : 'Save Current Theme'}
                  </Button>
                </div>

                {savedThemes.length > 0 && (
                  <div className="flex flex-wrap gap-2 pt-1">
                    {savedThemes.map((st) => {
                      const active = accentColor === st.id;
                      return (
                        <div
                          key={st.id}
                          onClick={() => {
                            applySavedTheme(st.id);
                            setEditMode(st.mode);
                            pushToast(st.name, 'success');
                          }}
                          className={cn(
                            'group inline-flex items-center gap-2 px-3 py-1.5 rounded-xl border text-xs font-semibold cursor-pointer transition-all',
                            active
                              ? 'border-[var(--brand-primary)] bg-[var(--primary-soft)]'
                              : 'border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:bg-slate-500/10'
                          )}
                        >
                          <div className="flex items-center -space-x-1 rtl:space-x-reverse">
                            <span
                              className="w-3 h-3 rounded-full border border-slate-400/40"
                              style={{ backgroundColor: st.palette.canvasBg }}
                            />
                            <span
                              className="w-3 h-3 rounded-full border border-slate-400/40"
                              style={{ backgroundColor: st.palette.cardBg }}
                            />
                            <span
                              className="w-3 h-3 rounded-full border border-slate-400/40"
                              style={{ backgroundColor: st.palette.primaryAccent }}
                            />
                          </div>
                          {st.mode === 'dark' ? (
                            <Moon className="w-3 h-3 text-[var(--text-muted)] shrink-0" />
                          ) : (
                            <Sun className="w-3 h-3 text-[var(--text-muted)] shrink-0" />
                          )}
                          <span className="max-w-[140px] truncate">{st.name}</span>
                          <button
                            type="button"
                            title={language === 'ar' ? 'حذف الثيم المحفوظ' : 'Delete saved theme'}
                            onClick={(e) => {
                              e.stopPropagation();
                              deleteSavedTheme(st.id);
                              pushToast(
                                language === 'ar' ? `تم حذف الثيم: ${st.name}` : `Deleted: ${st.name}`,
                                'info'
                              );
                            }}
                            className="ms-0.5 p-0.5 rounded-md text-[var(--text-muted)] hover:text-rose-500 hover:bg-rose-500/10 transition-colors"
                          >
                            <Trash2 className="w-3 h-3" />
                          </button>
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>

              {/* Quick Accent Hex Input & Editable Swatches */}
              <div className="flex flex-wrap items-center gap-3 pt-1">
                <div className="flex items-center gap-2">
                  <span className="text-xs font-semibold text-[var(--text-muted)]">
                    {language === 'ar' ? 'كود اللون الرئيسي:' : 'Primary Hex:'}
                  </span>
                  <input
                    dir="ltr"
                    value={hexDraft}
                    onChange={(e) => {
                      const val = e.target.value;
                      setHexDraft(val);
                      const norm = normalizeHex6(val);
                      if (norm) setPaletteElement(editMode, 'primaryAccent', norm);
                    }}
                    maxLength={7}
                    className="w-24 h-8 rounded-lg border border-[var(--border-subtle)] bg-transparent px-2 text-xs font-mono uppercase focus:outline-none focus:ring-2 focus:ring-[var(--brand-primary)]/40"
                    placeholder="#2B4C6F"
                  />
                  <Button
                    size="sm"
                    variant="outline"
                    className="h-8 px-2.5 text-[11px]"
                    onClick={() => {
                      const ok = addSwatch(hexDraft);
                      if (ok) {
                        pushToast(
                          language === 'ar'
                            ? `تم حفظ اللون ${hexDraft.toUpperCase()}`
                            : `Saved swatch ${hexDraft.toUpperCase()}`,
                          'success'
                        );
                      } else {
                        pushToast(
                          language === 'ar'
                            ? 'اللون موجود مسبقاً أو الكود غير صالح'
                            : 'Color already saved or invalid hex',
                          'info'
                        );
                      }
                    }}
                  >
                    <Plus className="w-3 h-3" />
                    {language === 'ar' ? 'حفظ اللون' : 'Add'}
                  </Button>
                </div>
                <div className="flex flex-wrap items-center gap-2">
                  {swatches.map((hex) => (
                    <div key={hex} className="relative group">
                      <button
                        type="button"
                        title={hex}
                        onClick={() => setPaletteElement(editMode, 'primaryAccent', hex)}
                        className={cn(
                          'w-6 h-6 rounded-full border transition-transform hover:scale-110 block',
                          hex.toUpperCase() === activeEditPalette.primaryAccent.toUpperCase()
                            ? 'ring-2 ring-[var(--brand-primary)] border-white'
                            : 'border-slate-400/30'
                        )}
                        style={{ backgroundColor: hex }}
                      />
                      <button
                        type="button"
                        title={language === 'ar' ? 'حذف اللون' : 'Remove swatch'}
                        onClick={(e) => {
                          e.stopPropagation();
                          removeSwatch(hex);
                        }}
                        className="absolute -top-1.5 -end-1.5 w-3.5 h-3.5 rounded-full bg-rose-500 text-white flex items-center justify-center opacity-0 group-hover:opacity-100 focus:opacity-100 transition-opacity shadow-sm"
                      >
                        <X className="w-2.5 h-2.5" />
                      </button>
                    </div>
                  ))}
                  <button
                    type="button"
                    onClick={() => {
                      resetSwatches();
                      pushToast(
                        language === 'ar' ? 'تمت استعادة الألوان السريعة' : 'Restored default swatches',
                        'info'
                      );
                    }}
                    className="text-[11px] font-semibold text-[var(--text-muted)] hover:text-[var(--brand-primary)] px-1.5 py-0.5"
                  >
                    {language === 'ar' ? 'استعادة' : 'Reset'}
                  </button>
                </div>
              </div>
            </div>

            <div className="border-t border-[var(--surface-border)] pt-4 flex flex-wrap items-center justify-between gap-3">
              <div>
                <h3 className="text-sm font-bold">{t.settings.general.fontSize}</h3>
                <p className="text-xs text-[var(--muted-text)] tabular-nums">
                  {fontSize} px
                </p>
              </div>
              <input
                type="range"
                min={13}
                max={18}
                step={1}
                value={fontSize}
                onChange={(e) => setFontSize(Number(e.target.value))}
                className="w-44 accent-[var(--primary-color)]"
              />
            </div>

            {/* Independent Arabic & English Font Customization */}
            <div className="border-t border-[var(--surface-border)] pt-4 space-y-3">
              <div>
                <h3 className="text-sm font-bold">
                  {language === 'ar' ? 'تخصيص الخطوط (عربي وإنجليزي)' : 'Font Customization (Arabic & English)'}
                </h3>
                <p className="text-xs text-[var(--muted-text)]">
                  {language === 'ar'
                    ? 'اختر خطاً مستقلاً للنصوص العربية وآخر للنصوص الإنجليزية مع معاينة فورية.'
                    : 'Choose separate fonts for Arabic and English text with a live preview.'}
                </p>
              </div>

              <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <label className="block text-xs font-semibold text-[var(--color-title)]">
                      {language === 'ar' ? 'خط النصوص العربية' : 'Arabic Font'}
                    </label>
                    <label className="text-[11px] font-semibold text-[var(--primary-color)] hover:underline cursor-pointer">
                      <input
                        type="file"
                        accept=".ttf,.otf,.woff,.woff2"
                        className="hidden"
                        onChange={async (e) => {
                          const file = e.target.files?.[0];
                          if (!file) return;
                          const name = file.name.replace(/\.(ttf|otf|woff2?)$/i, '');
                          try {
                            const buf = await file.arrayBuffer();
                            const face = new FontFace(name, buf);
                            await face.load();
                            document.fonts.add(face);
                            setArabicFont(name);
                            pushToast(
                              language === 'ar' ? `تم إضافة وتطبيق الخط العربي: ${name}` : `Loaded Arabic font: ${name}`,
                              'success'
                            );
                          } catch {
                            pushToast(
                              language === 'ar' ? 'تعذّر تحميل ملف الخط' : 'Failed to load font file',
                              'error'
                            );
                          }
                          e.target.value = '';
                        }}
                      />
                      {language === 'ar' ? '+ خط من جهازي' : '+ Import font'}
                    </label>
                  </div>
                  <select
                    value={arabicFont}
                    onChange={(e) => setArabicFont(e.target.value as ArabicFontFamily)}
                    className="w-full h-10 rounded-xl border border-[var(--surface-border)] bg-[var(--background)] px-3 text-sm text-[var(--color-title)] focus:border-[var(--primary-color)] focus:outline-none focus:ring-2 focus:ring-[var(--primary-color)]/25"
                  >
                    {!ARABIC_FONTS.some((f) => f.id === arabicFont) && (
                      <option value={arabicFont}>{arabicFont} ({language === 'ar' ? 'مخصص' : 'Custom'})</option>
                    )}
                    {ARABIC_FONTS.map((f) => (
                      <option key={f.id} value={f.id}>
                        {f.label}
                      </option>
                    ))}
                  </select>
                </div>

                <div className="space-y-1.5">
                  <div className="flex items-center justify-between gap-2">
                    <label className="block text-xs font-semibold text-[var(--color-title)]">
                      {language === 'ar' ? 'خط النصوص الإنجليزية' : 'English Font'}
                    </label>
                    <label className="text-[11px] font-semibold text-[var(--primary-color)] hover:underline cursor-pointer">
                      <input
                        type="file"
                        accept=".ttf,.otf,.woff,.woff2"
                        className="hidden"
                        onChange={async (e) => {
                          const file = e.target.files?.[0];
                          if (!file) return;
                          const name = file.name.replace(/\.(ttf|otf|woff2?)$/i, '');
                          try {
                            const buf = await file.arrayBuffer();
                            const face = new FontFace(name, buf);
                            await face.load();
                            document.fonts.add(face);
                            setEnglishFont(name);
                            pushToast(
                              language === 'ar' ? `تم إضافة وتطبيق الخط الإنجليزي: ${name}` : `Loaded English font: ${name}`,
                              'success'
                            );
                          } catch {
                            pushToast(
                              language === 'ar' ? 'تعذّر تحميل ملف الخط' : 'Failed to load font file',
                              'error'
                            );
                          }
                          e.target.value = '';
                        }}
                      />
                      {language === 'ar' ? '+ خط من جهازي' : '+ Import font'}
                    </label>
                  </div>
                  <select
                    value={englishFont}
                    onChange={(e) => setEnglishFont(e.target.value as EnglishFontFamily)}
                    className="w-full h-10 rounded-xl border border-[var(--surface-border)] bg-[var(--background)] px-3 text-sm text-[var(--color-title)] focus:border-[var(--primary-color)] focus:outline-none focus:ring-2 focus:ring-[var(--primary-color)]/25"
                  >
                    {!ENGLISH_FONTS.some((f) => f.id === englishFont) && (
                      <option value={englishFont}>{englishFont} ({language === 'ar' ? 'مخصص' : 'Custom'})</option>
                    )}
                    {ENGLISH_FONTS.map((f) => (
                      <option key={f.id} value={f.id}>
                        {f.label}
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              {/* Live bilingual font preview */}
              <div className="rounded-xl border border-[var(--surface-border)] bg-[var(--background)] p-3.5 grid grid-cols-1 md:grid-cols-2 gap-3">
                <div dir="rtl" className="space-y-1">
                  <span className="text-[11px] font-semibold text-[var(--muted-text)]">
                    معاينة الخط العربي ({arabicFont})
                  </span>
                  <p className="text-sm font-semibold text-[var(--color-title)] leading-relaxed">
                    هينت — ترجمة فورية ذكية تعمل دون إنترنت بالكامل.
                  </p>
                </div>
                <div dir="ltr" className="space-y-1 border-t md:border-t-0 md:border-s border-[var(--surface-border)] pt-2 md:pt-0 md:ps-3">
                  <span className="text-[11px] font-semibold text-[var(--muted-text)]">
                    English Font Preview ({englishFont})
                  </span>
                  <p className="text-sm font-semibold text-[var(--color-title)] leading-relaxed">
                    Hint — Instant offline translation & smart dictionary.
                  </p>
                </div>
              </div>
            </div>

            <div className="border-t border-[var(--surface-border,#E5E0D5)] pt-4">
              <Switch
                checked={autostart}
                onChange={(checked) => {
                  setAutostart(checked);
                  void setAppSetting('autostart', checked ? 'true' : 'false');
                }}
                label={t.settings.general.autostart}
                description={t.settings.general.autostartDesc}
                className="w-full"
              />
            </div>

            <div className="border-t border-[var(--border-subtle)] pt-4 flex flex-wrap items-center justify-between gap-3">
              <div>
                <h3 className="text-sm font-bold">{t.settings.general.replayTour}</h3>
                <p className="text-xs text-[var(--text-muted)]">
                  {t.settings.general.replayTourDesc}
                </p>
              </div>
              <Button
                size="sm"
                variant="outline"
                onClick={() => window.dispatchEvent(new CustomEvent('hint://start-tour'))}
              >
                <Compass className="w-3.5 h-3.5 text-[var(--brand-primary)]" />
                {t.settings.general.replayTour}
              </Button>
            </div>
          </Card>
        </div>
      )}

      {/* TAB 2: Shortcuts */}
      {tab === 'shortcuts' && (
        <Card className="p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div>
              <h3 className="text-sm font-bold">{t.settings.shortcuts.title}</h3>
              <p className="text-xs text-[var(--muted-text,#52606D)]">
                {t.settings.shortcuts.desc}
              </p>
            </div>
            <Button size="sm" variant="outline" onClick={resetAllKeybindings}>
              <RotateCcw className="w-3.5 h-3.5" />
              {t.common.resetAll}
            </Button>
          </div>

          <div className="space-y-2.5">
            {keybindings.map((kb) => {
              const isCapturing = capturingAction === kb.action;
              return (
                <div
                  key={kb.action}
                  className={cn(
                    'flex flex-wrap items-center justify-between gap-3 p-3.5 rounded-xl border',
                    kb.conflictWith
                      ? 'border-[var(--brand-accent)]/50 bg-[var(--brand-accent)]/10'
                      : 'border-[var(--surface-border,#E5E0D5)] bg-slate-500/5'
                  )}
                >
                  <div className="space-y-0.5">
                    <p className="text-sm font-semibold">
                      {t.settings.shortcuts.actions[kb.action]}
                    </p>
                    {kb.conflictWith && (
                      <p className="text-[11px] text-[var(--brand-accent)] inline-flex items-center gap-1 font-semibold">
                        <AlertTriangle className="w-3 h-3" />
                        {t.settings.shortcuts.conflictWarning}
                      </p>
                    )}
                  </div>

                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      data-shortcut-capturing={isCapturing ? 'true' : undefined}
                      onClick={() => setCapturingAction(isCapturing ? null : kb.action)}
                      onMouseDown={(e) => isCapturing && handleShortcutMouseDown(e, kb.action)}
                      onContextMenu={(e) => {
                        if (isCapturing) {
                          e.preventDefault();
                          e.stopPropagation();
                        }
                      }}
                      onKeyDown={(e) => isCapturing && handleShortcutKeyDown(e, kb.action)}
                      className={cn(
                        'min-w-[160px] px-3 py-1.5 rounded-xl border font-mono text-xs font-bold text-center transition-colors focus:outline-none focus:ring-2 focus:ring-[var(--brand-primary)]/40',
                        isCapturing
                          ? 'border-[var(--brand-primary)] bg-[var(--primary-soft)] text-[var(--brand-primary)]'
                          : 'border-[var(--border-subtle)] bg-[var(--bg-surface)]'
                      )}
                    >
                      {isCapturing
                        ? language === 'ar'
                          ? 'اضغط المفاتيح أو Alt+Click...'
                          : 'Press keys or Alt+Click...'
                        : kb.shortcut}
                    </button>

                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => {
                        resetKeybinding(kb.action);
                        saveKeybinding(kb.action, kb.defaultShortcut);
                      }}
                      title={t.common.reset}
                    >
                      <RotateCcw className="w-3.5 h-3.5" />
                    </Button>
                  </div>
                </div>
              );
            })}
          </div>
        </Card>
      )}

      {/* TAB 3: Typing Assistant & App Rules */}
      {tab === 'typing' && (
        <div className="space-y-4">
          <Card className="p-5 space-y-5">
            <Switch
              checked={typing.enabled}
              onChange={(checked) => {
                updateTyping({ enabled: checked });
                void setAppSetting('typing_enabled', checked ? 'true' : 'false');
              }}
              label={t.settings.typing.enableTitle}
              description={t.settings.typing.enableDesc}
              className="w-full"
            />

            <div className="border-t border-[var(--surface-border,#E5E0D5)] pt-4">
              <Switch
                checked={typing.wordSegmentation}
                onChange={(checked) => {
                  updateTyping({ wordSegmentation: checked });
                  void setAppSetting('word_segmentation', checked ? 'true' : 'false');
                }}
                label={t.settings.typing.segmentationTitle}
                description={t.settings.typing.segmentationDesc}
                className="w-full"
              />
            </div>

            <div className="border-t border-[var(--surface-border,#E5E0D5)] pt-4 space-y-2.5">
              <h3 className="text-sm font-bold">{t.settings.typing.codeAwareTitle}</h3>
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                {(
                  [
                    [
                      'auto_pause',
                      t.settings.typing.autoPause,
                      t.settings.typing.autoPauseDesc,
                    ],
                    [
                      'code_keywords_only',
                      t.settings.typing.codeKeywordsOnly,
                      t.settings.typing.codeKeywordsOnlyDesc,
                    ],
                  ] as Array<[CodeAwareMode, string, string]>
                ).map(([mode, title, desc]) => (
                  <button
                    key={mode}
                    type="button"
                    onClick={() => {
                      updateTyping({ codeAwareMode: mode });
                      void setAppSetting('code_aware_mode', mode);
                    }}
                    className={cn(
                      'p-3.5 rounded-xl border text-start space-y-1 transition-all',
                      typing.codeAwareMode === mode
                        ? 'border-[var(--primary-color,#2B4C6F)] bg-[var(--primary-soft,rgba(20,184,166,0.12))]'
                        : 'border-[var(--surface-border,#E5E0D5)] hover:bg-slate-500/5'
                    )}
                  >
                    <p className="text-xs font-bold">{title}</p>
                    <p className="text-[11px] text-[var(--muted-text,#52606D)] leading-relaxed">
                      {desc}
                    </p>
                  </button>
                ))}
              </div>
            </div>

            <div className="border-t border-[var(--surface-border,#E5E0D5)] pt-4 space-y-3">
              <div>
                <h3 className="text-sm font-bold">
                  {language === 'ar'
                    ? 'اختصارات شريط الاقتراحات'
                    : 'Suggestion Bar Shortcuts'}
                </h3>
                <p className="text-xs text-[var(--muted-text,#52606D)]">
                  {language === 'ar'
                    ? 'اختر مفتاح قبول الاقتراح ومفاتيح التنقّل بين الكلمات المقترحة بما يناسبك.'
                    : 'Customize which keys accept a suggestion and navigate between chips.'}
                </p>
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                <div className="space-y-1.5">
                  <label className="block text-xs font-semibold">
                    {language === 'ar' ? 'مفتاح قبول الاقتراح' : 'Accept Suggestion Key'}
                  </label>
                  <select
                    value={typingAcceptKey}
                    onChange={(e) => {
                      const val = e.target.value;
                      setTypingAcceptKey(val);
                      void setAppSetting('typing_accept_key', val);
                      pushToast(
                        language === 'ar'
                          ? `تم ضبط مفتاح القبول: ${val}`
                          : `Accept key set to: ${val}`,
                        'success'
                      );
                    }}
                    className="w-full h-10 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-sm font-mono focus:outline-none focus:ring-2 focus:ring-[var(--brand-primary)]/30"
                  >
                    <option value="Tab">Tab</option>
                    <option value="Enter">Enter</option>
                    <option value="Ctrl+Space">Ctrl+Space</option>
                    <option value="Alt+Space">Alt+Space</option>
                    <option value="Ctrl+Enter">Ctrl+Enter</option>
                    <option value="Shift+Tab">Shift+Tab</option>
                  </select>
                </div>

                <div className="space-y-1.5">
                  <label className="block text-xs font-semibold">
                    {language === 'ar' ? 'مفاتيح التنقّل بين الاقتراحات' : 'Navigate Suggestions Keys'}
                  </label>
                  <select
                    value={typingNavMode}
                    onChange={(e) => {
                      const val = e.target.value;
                      setTypingNavMode(val);
                      void setAppSetting('typing_nav_mode', val);
                      pushToast(
                        language === 'ar'
                          ? `تم ضبط مفاتيح التنقّل: ${val}`
                          : `Navigation mode set to: ${val}`,
                        'success'
                      );
                    }}
                    className="w-full h-10 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-sm font-mono focus:outline-none focus:ring-2 focus:ring-[var(--brand-primary)]/30"
                  >
                    <option value="Alt+Arrows">Alt + ← / →</option>
                    <option value="Ctrl+Arrows">Ctrl + ← / →</option>
                    <option value="Ctrl+Shift+Arrows">Ctrl + Shift + ← / →</option>
                    <option value="UpDown">↑ / ↓</option>
                  </select>
                </div>
              </div>
            </div>
          </Card>

          {/* Live Typing Hook Diagnostics Card */}
          <Card className="p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Activity className="w-4 h-4 text-[var(--brand-primary)]" />
                <div>
                  <h3 className="text-sm font-bold">{t.settings.typing.diagnosticsTitle}</h3>
                  <p className="text-[11px] text-[var(--text-muted)]">
                    {t.settings.typing.diagnosticsDesc}
                  </p>
                </div>
              </div>
              <div className="flex items-center gap-2">
                <span className="text-[10px] text-[var(--text-muted)]">
                  {t.settings.typing.diagnosticsLive}
                </span>
                {diagnostics ? (
                  <Badge variant={diagnostics.hookInstalled ? 'success' : 'warning'}>
                    {diagnostics.hookInstalled
                      ? t.settings.typing.hookActive
                      : t.settings.typing.hookInactive}
                  </Badge>
                ) : (
                  <Badge variant="neutral">
                    {isTauriRuntime() ? t.settings.typing.hookInactive : '—'}
                  </Badge>
                )}
              </div>
            </div>

            {diagnostics ? (
              <div className="grid grid-cols-2 sm:grid-cols-5 gap-2">
                <div className="p-2.5 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5">
                  <p className="text-[10px] text-[var(--text-muted)]">
                    {t.settings.typing.keysCaptured}
                  </p>
                  <p className="text-sm font-extrabold tabular-nums mt-0.5">
                    {diagnostics.eventsReceived}
                  </p>
                </div>
                <div className="p-2.5 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5">
                  <p className="text-[10px] text-[var(--text-muted)]">
                    {t.settings.typing.lastApp}
                  </p>
                  <p dir="ltr" className="text-xs font-mono font-bold truncate mt-1">
                    {diagnostics.lastProc || '—'}
                  </p>
                </div>
                <div className="p-2.5 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5">
                  <p className="text-[10px] text-[var(--text-muted)]">
                    {t.settings.typing.lastPrefix}
                  </p>
                  <p dir="auto" className="text-xs font-bold truncate mt-1">
                    {diagnostics.lastPrefix || '—'}
                  </p>
                </div>
                <div className="p-2.5 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5">
                  <p className="text-[10px] text-[var(--text-muted)]">
                    {t.settings.typing.lastRule}
                  </p>
                  <p dir="ltr" className="text-xs font-mono font-bold truncate mt-1">
                    {diagnostics.lastRuleMode || '—'}
                  </p>
                </div>
                <div className="p-2.5 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5">
                  <p className="text-[10px] text-[var(--text-muted)]">
                    {t.settings.typing.lastSuggestions}
                  </p>
                  <p className="text-sm font-extrabold tabular-nums mt-0.5">
                    {diagnostics.lastSuggestionCount}
                  </p>
                </div>
              </div>
            ) : (
              <p className="text-xs text-[var(--text-muted)] py-1">
                {t.settings.typing.diagnosticsUnavailable}
              </p>
            )}
          </Card>

          {/* Learned Personal Typing Memory */}
          <Card className="p-4 flex flex-wrap items-center justify-between gap-3">
            <div>
              <h3 className="text-sm font-bold">
                {language === 'ar'
                  ? 'القاموس الشخصي المتعلَّم (تعلّم أسلوبك تلقائياً)'
                  : 'Personal Learned Typing Memory'}
              </h3>
              <p className="text-[11px] text-[var(--text-muted)] mt-0.5">
                {language === 'ar'
                  ? 'يتعلّم Hint الكلمات والسياقات التي تكتبها باستمرار لتقديم اقتراحات أدق بلهجتك وأسلوبك (يُستثنى التطبيقات المحظورة).'
                  : 'Hint learns your frequent words and sentence transitions locally for smarter predictions (respecting blocked apps).'}
              </p>
              {learnedStats && (
                <div className="flex flex-wrap gap-2 mt-2">
                  <Badge variant="primary">
                    {language === 'ar'
                      ? `${learnedStats.words} كلمة متعلَّمة`
                      : `${learnedStats.words} learned words`}
                  </Badge>
                  <Badge variant="neutral">
                    {language === 'ar'
                      ? `${learnedStats.pairs} سياق جملة`
                      : `${learnedStats.pairs} learned contexts`}
                  </Badge>
                </div>
              )}
            </div>
            <Button
              size="sm"
              variant="outline"
              onClick={async () => {
                await clearLearnedTyping();
                setLearnedStats({ words: 0, pairs: 0 });
                pushToast(
                  language === 'ar'
                    ? 'تم مسح الكلمات والسياقات المتعلَّمة'
                    : 'Cleared learned typing words',
                  'info'
                );
              }}
            >
              <Trash2 className="w-3.5 h-3.5" />
              {language === 'ar' ? 'مسح الكلمات المتعلَّمة' : 'Clear Learned'}
            </Button>
          </Card>

          <Card className="p-5 space-y-3">
            <div>
              <h3 className="text-sm font-bold">{t.settings.typing.appRulesTitle}</h3>
              <p className="text-xs text-[var(--muted-text,#52606D)]">
                {t.settings.typing.appRulesDesc}
              </p>
            </div>

            <div className="overflow-x-auto">
              <table className="w-full text-xs">
                <thead>
                  <tr className="border-b border-[var(--surface-border,#E5E0D5)] text-[var(--muted-text,#52606D)]">
                    <th className="py-2 text-start font-semibold">
                      {t.settings.typing.appColumn}
                    </th>
                    <th className="py-2 text-start font-semibold">
                      {t.settings.typing.processColumn}
                    </th>
                    <th className="py-2 text-end font-semibold">
                      {t.settings.typing.modeColumn}
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {appRules.map((rule) => (
                    <tr
                      key={rule.id}
                      className="border-b border-[var(--surface-border,#E5E0D5)]/60 last:border-b-0"
                    >
                      <td className="py-2.5 font-semibold">{rule.displayName}</td>
                      <td dir="ltr" className="py-2.5 font-mono text-[var(--muted-text,#52606D)] text-start">
                        {rule.processName}
                      </td>
                      <td className="py-2.5 text-end">
                        <div className="inline-flex rounded-lg border border-[var(--surface-border,#E5E0D5)] overflow-hidden">
                          {(
                            [
                              ['allow', t.settings.typing.allow],
                              ['code_only', t.settings.typing.codeOnly],
                              ['block', t.settings.typing.block],
                            ] as Array<[AppRuleMode, string]>
                          ).map(([mode, label]) => (
                            <button
                              key={mode}
                              type="button"
                              onClick={() => {
                                updateAppRuleMode(rule.id, mode);
                                void upsertAppRuleBackend({ ...rule, mode });
                              }}
                              className={cn(
                                'px-2.5 py-1 text-[11px] font-semibold transition-colors',
                                rule.mode === mode
                                  ? mode === 'allow'
                                    ? 'bg-[var(--brand-secondary)] text-white'
                                    : mode === 'block'
                                    ? 'bg-rose-500 text-white'
                                    : 'bg-[var(--brand-primary)] text-white'
                                  : 'hover:bg-slate-500/10'
                              )}
                            >
                              {label}
                            </button>
                          ))}
                        </div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </Card>
        </div>
      )}

      {/* TAB 4: Personal Glossary */}
      {tab === 'glossary' && (
        <div className="space-y-4">
          <Card className="p-5 space-y-4">
            <div>
              <h3 className="text-sm font-bold">{t.settings.glossary.title}</h3>
              <p className="text-xs text-[var(--muted-text,#52606D)]">
                {t.settings.glossary.desc}
              </p>
            </div>

            <form
              onSubmit={handleAddGlossary}
              className="grid grid-cols-1 md:grid-cols-12 gap-3 items-end"
            >
              <div className="md:col-span-4">
                <Input
                  label={t.settings.glossary.termLabel}
                  value={term}
                  onChange={(e) => setTerm(e.target.value)}
                  placeholder="Code Shield"
                />
              </div>
              <div className="md:col-span-4">
                <Input
                  label={t.settings.glossary.preferredLabel}
                  value={preferred}
                  onChange={(e) => setPreferred(e.target.value)}
                  disabled={keepAsIs}
                  placeholder="درع الكود"
                />
              </div>
              <div className="md:col-span-4 flex flex-wrap items-center justify-between gap-2 pb-1">
                <div className="flex flex-col gap-1">
                  <label className="inline-flex items-center gap-1.5 text-xs font-semibold cursor-pointer">
                    <input
                      type="checkbox"
                      checked={keepAsIs}
                      onChange={(e) => setKeepAsIs(e.target.checked)}
                    />
                    {t.settings.glossary.keepAsIsLabel}
                  </label>
                  <label className="inline-flex items-center gap-1.5 text-xs font-semibold cursor-pointer">
                    <input
                      type="checkbox"
                      checked={caseSensitive}
                      onChange={(e) => setCaseSensitive(e.target.checked)}
                    />
                    {t.settings.glossary.caseSensitiveLabel}
                  </label>
                </div>
                <Button type="submit" size="sm" disabled={!term.trim()}>
                  <Plus className="w-3.5 h-3.5" />
                  {t.settings.glossary.addTerm}
                </Button>
              </div>
            </form>
          </Card>

          {glossary.length === 0 ? (
            <EmptyState
              icon={BookMarked}
              title={t.settings.glossary.emptyTitle}
              description={t.settings.glossary.emptyDesc}
            />
          ) : (
            <div className="space-y-2">
              {glossary.map((entry) => (
                <Card
                  key={entry.id}
                  className="p-3.5 flex flex-wrap items-center justify-between gap-3"
                >
                  <div className="flex flex-wrap items-center gap-2.5 text-sm">
                    <span dir="auto" className="font-bold">
                      {entry.term}
                    </span>
                    <span className="text-[var(--muted-text,#52606D)]">→</span>
                    <span dir="auto" className="text-[var(--primary-color)] font-semibold">
                      {entry.preferredTranslation}
                    </span>
                    {entry.keepAsIs && (
                      <Badge variant="neutral">{t.settings.glossary.keepAsIsLabel}</Badge>
                    )}
                    {entry.caseSensitive && (
                      <Badge variant="warning">{t.settings.glossary.caseSensitiveLabel}</Badge>
                    )}
                  </div>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => {
                      deleteGlossaryEntry(entry.id);
                      void deleteGlossaryBackend(entry.id);
                    }}
                    className="hover:text-rose-500"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </Button>
                </Card>
              ))}
            </div>
          )}
        </div>
      )}
    </div>
  );
};
