import React, { useEffect } from 'react';
import {
  BookOpen,
  Compass,
  Cpu,
  FileText,
  Globe,
  History,
  Languages,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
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
    sidebarCollapsed,
    activeModelTier,
    typing,
    toasts,
    setActiveTab,
    toggleSidebar,
    setActiveModelId,
    setActiveModelTier,
    toggleLanguage,
    toggleTheme,
    dismissToast,
  } = useAppStore();

  useEffect(() => {
    listModels().then((list) => {
      const active = list.find((m) => m.status === 'active');
      if (active) {
        setActiveModelId(active.id);
        setActiveModelTier(language === 'ar' ? active.nameAr : active.nameEn);
      } else {
        setActiveModelId(null);
        setActiveModelTier(null);
      }
    });
  }, [setActiveModelId, setActiveModelTier, language]);

  const t = getTranslations(language);
  const isRtl = language === 'ar';

  return (
    <div
      dir={isRtl ? 'rtl' : 'ltr'}
      className="flex h-screen w-screen overflow-hidden bg-[var(--bg-canvas)] text-[var(--text-primary)] transition-colors"
    >
      {/* Collapsible Sidebar (right side in RTL Arabic, left side in LTR English) */}
      <aside
        className={cn(
          'shrink-0 flex flex-col border-e border-[var(--border-subtle)] bg-[var(--bg-surface)] select-none transition-all duration-200',
          sidebarCollapsed ? 'w-[72px]' : 'w-64'
        )}
      >
        {/* Brand & Collapse Toggle */}
        <div
          className={cn(
            'py-4 flex items-center border-b border-[var(--border-subtle)]',
            sidebarCollapsed ? 'px-2 flex-col gap-2.5' : 'px-4 justify-between gap-2'
          )}
        >
          <div className={cn('flex items-center gap-3 min-w-0', sidebarCollapsed && 'justify-center')}>
            <img
              src="/hint-icon.png"
              alt="Hint"
              className="w-9 h-9 rounded-xl shadow-sm shrink-0"
            />
            {!sidebarCollapsed && (
              <div className="min-w-0">
                <div className="flex items-center gap-2">
                  <h1 className="text-lg font-extrabold tracking-tight leading-none">
                    {t.brand.name}
                  </h1>
                  <span className="text-[10px] font-semibold px-1.5 py-0.5 rounded-md bg-[var(--primary-soft)] text-[var(--brand-primary)]">
                    {t.brand.version}
                  </span>
                </div>
                <p className="text-[11px] text-[var(--text-muted)] truncate mt-1">
                  {t.brand.tagline}
                </p>
              </div>
            )}
          </div>

          <button
            type="button"
            onClick={toggleSidebar}
            title={
              sidebarCollapsed
                ? language === 'ar'
                  ? 'توسيع القائمة الجانبية'
                  : 'Expand sidebar'
                : language === 'ar'
                  ? 'طي القائمة الجانبية'
                  : 'Collapse sidebar'
            }
            className="p-1.5 rounded-lg text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-slate-500/10 transition-colors shrink-0"
          >
            {sidebarCollapsed ? (
              <PanelLeftOpen className={cn('w-4 h-4', isRtl && 'rotate-180')} />
            ) : (
              <PanelLeftClose className={cn('w-4 h-4', isRtl && 'rotate-180')} />
            )}
          </button>
        </div>

        {/* Navigation */}
        <nav className={cn('flex-1 overflow-y-auto py-4 space-y-1', sidebarCollapsed ? 'px-2' : 'px-3')}>
          {NAV_ITEMS.map(({ id, icon: Icon, key }) => {
            const active = activeTab === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => setActiveTab(id)}
                title={sidebarCollapsed ? t.nav[key] : undefined}
                className={cn(
                  'w-full flex items-center rounded-xl text-sm font-semibold transition-all duration-150',
                  sidebarCollapsed
                    ? 'justify-center p-2.5'
                    : 'gap-3 px-3.5 py-2.5 text-start',
                  active
                    ? 'bg-[var(--primary-soft)] text-[var(--brand-primary)] shadow-sm'
                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-slate-500/10'
                )}
              >
                <Icon className="w-4 h-4 shrink-0" />
                {!sidebarCollapsed && <span className="truncate">{t.nav[key]}</span>}
              </button>
            );
          })}
        </nav>

        {/* Bottom status & quick toggles */}
        <div className={cn('border-t border-[var(--border-subtle)] space-y-2.5', sidebarCollapsed ? 'p-2' : 'p-3')}>
          {/* Active Model Indicator */}
          <button
            type="button"
            onClick={() => setActiveTab('models')}
            title={
              activeModelTier
                ? `${t.sidebar.modelReady}: ${activeModelTier}`
                : t.sidebar.noModelLoaded
            }
            className={cn(
              'w-full rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 hover:bg-slate-500/10 transition-colors',
              sidebarCollapsed ? 'p-2.5 flex items-center justify-center' : 'p-2.5 text-start'
            )}
          >
            {sidebarCollapsed ? (
              <span
                className={cn(
                  'w-2.5 h-2.5 rounded-full',
                  activeModelTier ? 'bg-[var(--brand-secondary)]' : 'bg-[var(--brand-accent)]'
                )}
              />
            ) : (
              <>
                <div className="flex items-center gap-2">
                  <span
                    className={cn(
                      'w-2 h-2 rounded-full shrink-0',
                      activeModelTier ? 'bg-[var(--brand-secondary)]' : 'bg-[var(--brand-accent)]'
                    )}
                  />
                  <span className="text-[11px] font-semibold leading-snug truncate">
                    {activeModelTier ? `${t.sidebar.modelReady}: ${activeModelTier}` : t.sidebar.noModelLoaded}
                  </span>
                </div>
                <div className="mt-1.5 flex items-center gap-1.5 text-[10px] text-[var(--text-muted)]">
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
              </>
            )}
          </button>

          {/* Guided tour replay button */}
          <button
            type="button"
            onClick={() => window.dispatchEvent(new CustomEvent('hint://start-tour'))}
            title={t.sidebar.guidedTour}
            className={cn(
              'w-full flex items-center justify-center gap-1.5 rounded-xl border border-[var(--border-subtle)] text-xs font-semibold text-[var(--text-muted)] hover:text-[var(--brand-primary)] hover:bg-slate-500/10 transition-colors',
              sidebarCollapsed ? 'p-2' : 'px-2.5 py-2'
            )}
          >
            <Compass className="w-3.5 h-3.5 text-[var(--brand-primary)] shrink-0" />
            {!sidebarCollapsed && <span className="truncate">{t.sidebar.guidedTour}</span>}
          </button>

          {/* Theme & Language toggles */}
          <div className={cn('grid gap-2', sidebarCollapsed ? 'grid-cols-1' : 'grid-cols-2')}>
            <button
              type="button"
              onClick={toggleTheme}
              className={cn(
                'flex items-center justify-center gap-1.5 rounded-xl border border-[var(--border-subtle)] text-xs font-semibold hover:bg-slate-500/10 transition-colors',
                sidebarCollapsed ? 'p-2' : 'px-2.5 py-2'
              )}
              title={theme === 'dark' ? t.sidebar.lightMode : t.sidebar.darkMode}
            >
              {theme === 'dark' ? (
                <Sun className="w-3.5 h-3.5 text-[var(--brand-accent)] shrink-0" />
              ) : (
                <Moon className="w-3.5 h-3.5 text-[var(--text-muted)] shrink-0" />
              )}
              {!sidebarCollapsed && (
                <span className="truncate">
                  {theme === 'dark' ? t.sidebar.lightMode : t.sidebar.darkMode}
                </span>
              )}
            </button>

            <button
              type="button"
              onClick={toggleLanguage}
              title={t.sidebar.switchLang}
              className={cn(
                'flex items-center justify-center gap-1.5 rounded-xl border border-[var(--border-subtle)] text-xs font-semibold hover:bg-slate-500/10 transition-colors',
                sidebarCollapsed ? 'p-2' : 'px-2.5 py-2'
              )}
            >
              <Globe className="w-3.5 h-3.5 text-[var(--brand-primary)] shrink-0" />
              {!sidebarCollapsed && <span className="truncate">{t.sidebar.switchLang}</span>}
            </button>
          </div>
        </div>
      </aside>

      {/* Main Content */}
      <main className="flex-1 min-w-0 h-full overflow-y-auto">
        <div className="max-w-6xl mx-auto p-6 pb-20 min-h-full">{children}</div>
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
