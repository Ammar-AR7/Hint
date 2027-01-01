import React, { useEffect, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  BookMarked,
  Compass,
  Keyboard,
  Palette,
  Plus,
  RotateCcw,
  Sparkles,
  Trash2,
} from 'lucide-react';
import { Badge, Button, Card, EmptyState, Input, Switch, cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import {
  getTypingDiagnostics,
  isTauriRuntime,
  listKeybindings,
  saveKeybinding,
  saveKeybindingDetailed,
  syncAppRules,
  syncGlossary,
} from '@/hooks/useHintIpc';
import type {
  AccentColor,
  AppRuleMode,
  ArabicFontFamily,
  CodeAwareMode,
  EnglishFontFamily,
  ShortcutAction,
  TypingDiagnostics,
} from '@/types';

type SettingsTab = 'general' | 'shortcuts' | 'typing' | 'glossary';

const ACCENTS: Array<{ id: AccentColor; color: string; labelAr: string; labelEn: string }> = [
  { id: 'morning-blue', color: '#2B4C6F', labelAr: 'أزرق الصباح العميق (الافتراضي)', labelEn: 'Deep Morning Blue' },
  { id: 'offline-teal', color: '#3B8070', labelAr: 'تيل العمل أوفلاين', labelEn: 'Calm Offline Teal' },
  { id: 'hint-amber', color: '#D99B52', labelAr: 'كهرمان التلميح الدافئ', labelEn: 'Warm Hint Amber' },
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
    autostart,
    keybindings,
    typing,
    appRules,
    glossary,
    setLanguage,
    setTheme,
    setAccentColor,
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

  useEffect(() => {
    listKeybindings().then((bindings) => {
      if (bindings && bindings.length > 0) {
        setKeybindings(bindings);
      }
    });
  }, [setKeybindings]);

  useEffect(() => {
    if (tab !== 'typing') return;
    let cancelled = false;
    const poll = async () => {
      const res = await getTypingDiagnostics();
      if (!cancelled) setDiagnostics(res);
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
                  onClick={() => setLanguage('ar')}
                >
                  العربية (RTL)
                </Button>
                <Button
                  size="sm"
                  variant={language === 'en' ? 'primary' : 'outline'}
                  onClick={() => setLanguage('en')}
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

            <div className="border-t border-[var(--surface-border)] pt-4 space-y-2.5">
              <h3 className="text-sm font-bold">{t.settings.general.accentColor}</h3>
              <div className="flex flex-wrap items-center gap-2">
                {ACCENTS.map((a) => (
                  <button
                    key={a.id}
                    type="button"
                    onClick={() => setAccentColor(a.id)}
                    className={cn(
                      'inline-flex items-center gap-2 px-3 py-1.5 rounded-xl border text-xs font-semibold transition-all',
                      accentColor === a.id
                        ? 'border-[var(--primary-color)] ring-2 ring-[var(--primary-color)]/25'
                        : 'border-[var(--surface-border)] hover:bg-slate-500/5'
                    )}
                  >
                    <span
                      className="w-3.5 h-3.5 rounded-full"
                      style={{ backgroundColor: a.color }}
                    />
                    <span>{language === 'ar' ? a.labelAr : a.labelEn}</span>
                  </button>
                ))}

                {/* Custom Color Picker */}
                <label className="inline-flex items-center gap-2 px-3 py-1.5 rounded-xl border border-[var(--surface-border)] text-xs font-semibold cursor-pointer hover:bg-slate-500/5">
                  <input
                    type="color"
                    value={accentColor.startsWith('#') ? accentColor : '#2B4C6F'}
                    onChange={(e) => setAccentColor(e.target.value)}
                    className="w-4 h-4 rounded border-0 bg-transparent cursor-pointer p-0"
                  />
                  <span>{language === 'ar' ? 'لون مخصص' : 'Custom'}</span>
                </label>

                {accentColor !== 'morning-blue' && (
                  <button
                    type="button"
                    onClick={() => setAccentColor('morning-blue')}
                    className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-xl text-xs text-[var(--muted-text)] hover:text-[var(--text-primary)] hover:bg-slate-500/10"
                  >
                    <RotateCcw className="w-3 h-3" />
                    <span>{language === 'ar' ? 'الافتراضي' : 'Reset'}</span>
                  </button>
                )}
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
                onChange={setAutostart}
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
              onChange={(checked) => updateTyping({ enabled: checked })}
              label={t.settings.typing.enableTitle}
              description={t.settings.typing.enableDesc}
              className="w-full"
            />

            <div className="border-t border-[var(--surface-border,#E5E0D5)] pt-4">
              <Switch
                checked={typing.wordSegmentation}
                onChange={(checked) => updateTyping({ wordSegmentation: checked })}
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
                    onClick={() => updateTyping({ codeAwareMode: mode })}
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
                                syncAppRules(useAppStore.getState().appRules);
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
                      syncGlossary(useAppStore.getState().glossary);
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
