import React, { useEffect } from 'react';
import {
  BookOpen,
  Cpu,
  FileText,
  Globe,
  History,
  Languages,
  Moon,
  Settings,
  Sun,
  X,
} from 'lucide-react';
import { cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import { listModels } from '@/hooks/useHintIpc';
import type { NavTab } from '@/types';

interface AppShellProps {
  children: React.ReactNode;
}

const NAV_ITEMS: Array<{
  id: NavTab;
  icon: React.FC<{ className?: string }>;
  key: keyof ReturnType<typeof getTranslations>['nav'];
}> = [
  { id: 'translator', icon: Languages, key: 'translator' },
  { id: 'dictionary', icon: BookOpen, key: 'dictionary' },
  { id: 'pdf', icon: FileText, key: 'pdf' },
  { id: 'history', icon: History, key: 'history' },
  { id: 'models', icon: Cpu, key: 'models' },
  { id: 'settings', icon: Settings, key: 'settings' },
];

export const AppShell: React.FC<AppShellProps> = ({ children }) => {
  const {
    language,
    theme,
    activeTab,
    activeModelTier,
    typing,
    toasts,
    setActiveTab,
    setActiveModelTier,
    toggleLanguage,
    toggleTheme,
    dismissToast,
  } = useAppStore();

  useEffect(() => {
    listModels().then((list) => {
      const active = list.find((m) => m.status === 'active');
      if (active) setActiveModelTier(active.nameAr);
    });
  }, [setActiveModelTier]);

  const t = getTranslations(language);
  const isRtl = language === 'ar';

  return (
    <div
      dir={isRtl ? 'rtl' : 'ltr'}
      className="flex h-screen w-screen overflow-hidden bg-[var(--background,#F6F4EF)] text-[var(--foreground,#1F2933)]"
    >
      {/* Sidebar (right side in RTL Arabic, left side in LTR English) */}
      <aside className="w-64 shrink-0 flex flex-col border-e border-[var(--surface-border,#E5E0D5)] bg-[var(--surface-card,#FFFFFF)] select-none">
        {/* Brand */}
        <div className="px-5 py-5 flex items-center gap-3 border-b border-[var(--surface-border,#E5E0D5)]">
          <img
            src="/hint-icon.png"
            alt="Hint"
            className="w-10 h-10 rounded-xl shadow-sm shrink-0"
          />
          <div className="min-w-0">
            <div className="flex items-center gap-2">
              <h1 className="text-lg font-extrabold tracking-tight leading-none">
                {t.brand.name}
              </h1>
              <span className="text-[10px] font-semibold px-1.5 py-0.5 rounded-md bg-[var(--primary-soft,rgba(43,76,111,0.10))] text-[var(--primary-color,#2B4C6F)]">
                {t.brand.version}
              </span>
            </div>
            <p className="text-[11px] text-[var(--muted-text,#52606D)] truncate mt-1">
              {t.brand.tagline}
            </p>
          </div>
        </div>

        {/* Navigation */}
        <nav className="flex-1 overflow-y-auto px-3 py-4 space-y-1">
          {NAV_ITEMS.map(({ id, icon: Icon, key }) => {
            const active = activeTab === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => setActiveTab(id)}
                className={cn(
                  'w-full flex items-center gap-3 px-3.5 py-2.5 rounded-xl text-sm font-semibold transition-all duration-150 text-start',
                  active
                    ? 'bg-[var(--primary-soft,rgba(43,76,111,0.10))] text-[var(--primary-color,#2B4C6F)] shadow-sm'
                    : 'text-[var(--muted-text,#52606D)] hover:text-[var(--foreground,#1F2933)] hover:bg-slate-500/10'
                )}
              >
                <Icon className="w-4 h-4 shrink-0" />
                <span className="truncate">{t.nav[key]}</span>
              </button>
            );
          })}
        </nav>

        {/* Bottom status & quick toggles */}
        <div className="p-3 border-t border-[var(--surface-border,#E5E0D5)] space-y-2.5">
          {/* Active Model Indicator */}
          <button
            type="button"
            onClick={() => setActiveTab('models')}
            className="w-full p-2.5 rounded-xl border border-[var(--surface-border,#E5E0D5)] bg-slate-500/5 hover:bg-slate-500/10 transition-colors text-start"
          >
            <div className="flex items-center gap-2">
              <span
                className={cn(
                  'w-2 h-2 rounded-full shrink-0',
                  activeModelTier ? 'bg-[var(--brand-secondary)]' : 'bg-[var(--brand-accent)]'
                )}
              />
              <span className="text-[11px] font-semibold leading-snug">
                {activeModelTier ? `${t.sidebar.modelReady}: ${activeModelTier}` : t.sidebar.noModelLoaded}
              </span>
            </div>
            <div className="mt-1.5 flex items-center gap-1.5 text-[10px] text-[var(--muted-text,#52606D)]">
              <span
                className={cn(
                  'inline-block w-1.5 h-1.5 rounded-full',
                  typing.enabled ? 'bg-[var(--brand-secondary)]' : 'bg-slate-400'
                )}
              />
              <span>
                {typing.enabled ? t.sidebar.typingActive : t.sidebar.typingPaused}
              </span>
            </div>
          </button>

          {/* Theme & Language toggles */}
          <div className="grid grid-cols-2 gap-2">
            <button
              type="button"
              onClick={toggleTheme}
              className="flex items-center justify-center gap-1.5 px-2.5 py-2 rounded-xl border border-[var(--surface-border,#E5E0D5)] text-xs font-semibold hover:bg-slate-500/10 transition-colors"
              title={theme === 'dark' ? t.sidebar.lightMode : t.sidebar.darkMode}
            >
              {theme === 'dark' ? (
                <Sun className="w-3.5 h-3.5 text-[var(--brand-accent)]" />
              ) : (
                <Moon className="w-3.5 h-3.5 text-slate-600" />
              )}
              <span className="truncate">
                {theme === 'dark' ? t.sidebar.lightMode : t.sidebar.darkMode}
              </span>
            </button>

            <button
              type="button"
              onClick={toggleLanguage}
              className="flex items-center justify-center gap-1.5 px-2.5 py-2 rounded-xl border border-[var(--surface-border,#E5E0D5)] text-xs font-semibold hover:bg-slate-500/10 transition-colors"
            >
              <Globe className="w-3.5 h-3.5 text-[var(--primary-color,#2B4C6F)]" />
              <span className="truncate">{t.sidebar.switchLang}</span>
            </button>
          </div>
        </div>
      </aside>

      {/* Main Content */}
      <main className="flex-1 min-w-0 h-full overflow-y-auto">
        <div className="max-w-6xl mx-auto p-6 h-full">{children}</div>
      </main>

      {/* Lightweight Toast Stack */}
      {toasts.length > 0 && (
        <div className="fixed bottom-4 end-4 z-50 flex flex-col gap-2 max-w-sm">
          {toasts.map((toast) => (
            <div
              key={toast.id}
              className={cn(
                'flex items-center gap-2.5 px-4 py-2.5 rounded-xl border shadow-lg text-xs font-semibold backdrop-blur-md',
                toast.type === 'success' &&
                  'bg-emerald-50/95 dark:bg-emerald-950/90 border-emerald-200 dark:border-emerald-800 text-emerald-800 dark:text-emerald-200',
                toast.type === 'warning' &&
                  'bg-amber-50/95 dark:bg-amber-950/90 border-amber-200 dark:border-amber-800 text-amber-800 dark:text-amber-200',
                toast.type === 'error' &&
                  'bg-rose-50/95 dark:bg-rose-950/90 border-rose-200 dark:border-rose-800 text-rose-800 dark:text-rose-200',
                toast.type === 'info' &&
                  'bg-[var(--surface-card,#FFFFFF)]/95 border-[var(--surface-border,#E5E0D5)] text-[var(--foreground,#1F2933)]'
              )}
            >
              <span className="flex-1">{toast.message}</span>
              <button
                type="button"
                onClick={() => dismissToast(toast.id)}
                className="opacity-70 hover:opacity-100"
                aria-label={t.common.close}
              >
                <X className="w-3.5 h-3.5" />
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
};
