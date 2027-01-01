import React, { useCallback, useEffect, useRef, useState } from 'react';
import {
  BookOpen,
  ChevronLeft,
  ChevronRight,
  FileText,
  Keyboard,
  Languages,
  Layers,
  MousePointerClick,
  Palette,
  ShieldCheck,
  Sparkles,
  X,
} from 'lucide-react';
import { cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import {
  TOUR_START_EVENT,
  TOUR_STEPS,
  TOUR_STORAGE_KEY,
  type TourAccent,
  type TourIconName,
} from './tourSteps';

const TOUR_STYLES = `
@keyframes hint-tour-backdrop-in {
  from { opacity: 0; }
  to { opacity: 1; }
}
@keyframes hint-tour-card-in {
  from {
    opacity: 0;
    transform: translateY(12px) scale(0.985);
  }
  to {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}
@keyframes hint-tour-content-in {
  from {
    opacity: 0;
    transform: translateY(6px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}
.hint-tour-backdrop {
  animation: hint-tour-backdrop-in 220ms ease-out both;
}
.hint-tour-card {
  animation: hint-tour-card-in 280ms cubic-bezier(0.22, 1, 0.36, 1) both;
}
.hint-tour-content {
  animation: hint-tour-content-in 220ms ease-out both;
}
@media (prefers-reduced-motion: reduce) {
  .hint-tour-backdrop,
  .hint-tour-card,
  .hint-tour-content {
    animation: none !important;
  }
}
`;

function renderStepIcon(icon: TourIconName, className: string) {
  switch (icon) {
    case 'sparkles':
      return <Sparkles className={className} />;
    case 'languages':
      return <Languages className={className} />;
    case 'book':
      return <BookOpen className={className} />;
    case 'file':
      return <FileText className={className} />;
    case 'pointer':
      return <MousePointerClick className={className} />;
    case 'keyboard':
      return <Keyboard className={className} />;
    case 'layers':
      return <Layers className={className} />;
    case 'palette':
      return <Palette className={className} />;
  }
}

function getAccentStyle(accent: TourAccent): {
  iconBg: string;
  iconColor: string;
  badgeBg: string;
  badgeBorder: string;
  badgeText: string;
  bulletColor: string;
} {
  if (accent === 'secondary') {
    return {
      iconBg: 'rgba(59, 128, 112, 0.14)',
      iconColor: 'var(--brand-secondary)',
      badgeBg: 'rgba(59, 128, 112, 0.10)',
      badgeBorder: 'rgba(59, 128, 112, 0.28)',
      badgeText: 'var(--brand-secondary)',
      bulletColor: 'var(--brand-secondary)',
    };
  }
  if (accent === 'accent') {
    return {
      iconBg: 'rgba(217, 155, 82, 0.16)',
      iconColor: 'var(--brand-accent)',
      badgeBg: 'rgba(217, 155, 82, 0.12)',
      badgeBorder: 'rgba(217, 155, 82, 0.34)',
      badgeText: 'var(--brand-accent)',
      bulletColor: 'var(--brand-accent)',
    };
  }
  return {
    iconBg: 'var(--primary-soft, rgba(43, 76, 111, 0.10))',
    iconColor: 'var(--brand-primary)',
    badgeBg: 'var(--primary-soft, rgba(43, 76, 111, 0.10))',
    badgeBorder: 'rgba(43, 76, 111, 0.24)',
    badgeText: 'var(--brand-primary)',
    bulletColor: 'var(--brand-primary)',
  };
}

function isCompletedStored(): boolean {
  try {
    return Boolean(localStorage.getItem(TOUR_STORAGE_KEY));
  } catch {
    return false;
  }
}

function markCompletedStored() {
  try {
    localStorage.setItem(TOUR_STORAGE_KEY, '1');
  } catch {
    // ignore storage errors
  }
}

function clearCompletedStored() {
  try {
    localStorage.removeItem(TOUR_STORAGE_KEY);
  } catch {
    // ignore storage errors
  }
}

function isEditableTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT') return true;
  return target.isContentEditable;
}

export const OnboardingTour: React.FC = () => {
  const { language, activeTab, setActiveTab } = useAppStore();
  const isRtl = language === 'ar';
  const totalSteps = TOUR_STEPS.length;

  const [isOpen, setIsOpen] = useState<boolean>(() => !isCompletedStored());
  const [stepIndex, setStepIndex] = useState<number>(0);
  const didInitialSyncRef = useRef(false);

  const step = TOUR_STEPS[stepIndex] ?? TOUR_STEPS[0];
  const isWelcome = step.placement === 'center';
  const isFirst = stepIndex === 0;
  const isLast = stepIndex === totalSteps - 1;
  const accent = getAccentStyle(step.accent);
  const progressPct = ((stepIndex + 1) / totalSteps) * 100;

  const syncTabForStep = useCallback(
    (index: number) => {
      const targetTab = TOUR_STEPS[index]?.tab;
      if (targetTab && useAppStore.getState().activeTab !== targetTab) {
        setActiveTab(targetTab);
      }
    },
    [setActiveTab]
  );

  // Sync the initial screen once on mount when auto-opening on first visit
  useEffect(() => {
    if (didInitialSyncRef.current) return;
    didInitialSyncRef.current = true;
    if (isOpen) {
      syncTabForStep(0);
    }
  }, [isOpen, syncTabForStep]);

  // Re-launch listener: window.dispatchEvent(new CustomEvent('hint://start-tour'))
  useEffect(() => {
    const handleStartTour = () => {
      clearCompletedStored();
      setStepIndex(0);
      setIsOpen(true);
      syncTabForStep(0);
    };

    window.addEventListener(TOUR_START_EVENT, handleStartTour);
    return () => {
      window.removeEventListener(TOUR_START_EVENT, handleStartTour);
    };
  }, [syncTabForStep]);

  const closeTour = useCallback(() => {
    markCompletedStored();
    setIsOpen(false);
  }, []);

  const goToStep = useCallback(
    (nextIndex: number) => {
      const clamped = Math.max(0, Math.min(totalSteps - 1, nextIndex));
      setStepIndex(clamped);
      syncTabForStep(clamped);
    },
    [syncTabForStep, totalSteps]
  );

  const handleNext = useCallback(() => {
    if (isLast) {
      closeTour();
      return;
    }
    goToStep(stepIndex + 1);
  }, [closeTour, goToStep, isLast, stepIndex]);

  const handlePrev = useCallback(() => {
    if (isFirst) return;
    goToStep(stepIndex - 1);
  }, [goToStep, isFirst, stepIndex]);

  // Keyboard navigation: Escape closes; ArrowLeft/ArrowRight respect RTL direction
  useEffect(() => {
    if (!isOpen) return;

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        closeTour();
        return;
      }

      if (isEditableTarget(event.target)) return;

      if (event.key === 'ArrowRight') {
        event.preventDefault();
        if (isRtl) {
          handlePrev();
        } else {
          handleNext();
        }
      } else if (event.key === 'ArrowLeft') {
        event.preventDefault();
        if (isRtl) {
          handleNext();
        } else {
          handlePrev();
        }
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => {
      window.removeEventListener('keydown', handleKeyDown);
    };
  }, [closeTour, handleNext, handlePrev, isOpen, isRtl]);

  if (!isOpen) return null;

  const PrevIcon = isRtl ? ChevronRight : ChevronLeft;
  const NextIcon = isRtl ? ChevronLeft : ChevronRight;
  const isTabSynced = activeTab === step.tab;

  const primaryLabel = isFirst
    ? language === 'ar'
      ? 'ابدأ الجولة'
      : 'Start Tour'
    : isLast
      ? language === 'ar'
        ? 'ابدأ استخدام Hint'
        : 'Start Using Hint'
      : language === 'ar'
        ? 'التالي'
        : 'Next';

  return (
    <>
      <style>{TOUR_STYLES}</style>

      {/* Translucent backdrop — soft & non-blocking on walkthrough steps so users see the live screen */}
      <div
        aria-hidden="true"
        className={cn(
          'hint-tour-backdrop fixed inset-0 z-[60] transition-all duration-300',
          isWelcome
            ? 'bg-[#1F2933]/30 dark:bg-[#0B0F14]/55 backdrop-blur-[2px]'
            : 'pointer-events-none bg-[#1F2933]/10 dark:bg-[#0B0F14]/25'
        )}
      />

      {/* Floating Tour Card Container */}
      <div
        dir={isRtl ? 'rtl' : 'ltr'}
        className={cn(
          'fixed z-[70] pointer-events-none flex',
          isWelcome
            ? 'inset-0 items-center justify-center p-4'
            : 'bottom-5 end-5 items-end justify-end max-w-[calc(100vw-2.5rem)]'
        )}
      >
        <section
          role="dialog"
          aria-modal={isWelcome ? 'true' : 'false'}
          aria-labelledby="hint-tour-title"
          aria-describedby="hint-tour-desc"
          className={cn(
            'hint-tour-card pointer-events-auto relative overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)] transition-all duration-200',
            isWelcome
              ? 'w-full max-w-[540px] shadow-[0_24px_60px_-18px_rgba(31,41,51,0.32)] dark:shadow-[0_28px_70px_-18px_rgba(0,0,0,0.65)]'
              : 'w-[430px] max-w-full shadow-[0_18px_48px_-14px_rgba(31,41,51,0.28)] dark:shadow-[0_22px_56px_-14px_rgba(0,0,0,0.65)]'
          )}
        >
          {/* Thin top progress rail */}
          <div className="h-1 w-full bg-[var(--bg-canvas)] overflow-hidden">
            <div
              className="h-full transition-all duration-300 ease-out"
              style={{
                width: `${progressPct}%`,
                background: 'linear-gradient(90deg, var(--brand-primary), var(--brand-secondary))',
              }}
            />
          </div>

          <div className={cn(isWelcome ? 'p-6 sm:p-7' : 'p-5')}>
            {/* Top row: status badge / active screen pill + counter + close */}
            <div className="flex items-start justify-between gap-3">
              <div className="flex flex-wrap items-center gap-2 min-w-0">
                <span
                  className="inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[11px] font-semibold leading-none"
                  style={{
                    backgroundColor: accent.badgeBg,
                    borderColor: accent.badgeBorder,
                    color: accent.badgeText,
                  }}
                >
                  {isWelcome && <ShieldCheck className="w-3.5 h-3.5 shrink-0" />}
                  <span className="truncate">{step.badge[language]}</span>
                </span>

                {!isWelcome && (
                  <span className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-muted)] leading-none">
                    <span
                      className="w-1.5 h-1.5 rounded-full shrink-0"
                      style={{
                        backgroundColor: isTabSynced
                          ? 'var(--brand-secondary)'
                          : 'var(--brand-accent)',
                      }}
                    />
                    <span className="truncate">{step.screenLabel[language]}</span>
                  </span>
                )}
              </div>

              <div className="flex items-center gap-1.5 shrink-0">
                <span
                  dir="ltr"
                  className="rounded-lg bg-[var(--bg-canvas)] border border-[var(--border-subtle)] px-2 py-1 text-[11px] font-semibold tabular-nums text-[var(--text-muted)] leading-none"
                >
                  {stepIndex + 1} / {totalSteps}
                </span>
                <button
                  type="button"
                  onClick={closeTour}
                  aria-label={language === 'ar' ? 'إغلاق الجولة' : 'Close tour'}
                  title={language === 'ar' ? 'إغلاق (Esc)' : 'Close (Esc)'}
                  className="p-1.5 rounded-lg text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-canvas)] transition-colors"
                >
                  <X className="w-4 h-4" />
                </button>
              </div>
            </div>

            {/* Animated Step Body */}
            <div key={step.id} className="hint-tour-content mt-4">
              {isWelcome ? (
                <div className="flex items-center gap-4">
                  <div className="relative shrink-0">
                    <img
                      src="/hint-icon.png"
                      alt="Hint"
                      className="w-14 h-14 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-1 shadow-sm"
                    />
                    <span
                      className="absolute -bottom-1 -end-1 flex h-5 w-5 items-center justify-center rounded-full border-2 border-[var(--bg-surface)] text-white"
                      style={{ backgroundColor: 'var(--brand-secondary)' }}
                    >
                      <ShieldCheck className="w-3 h-3" />
                    </span>
                  </div>
                  <div className="min-w-0">
                    <h2
                      id="hint-tour-title"
                      className="text-xl font-bold tracking-tight text-[var(--text-primary)] leading-snug"
                    >
                      {step.title[language]}
                    </h2>
                    <p
                      id="hint-tour-desc"
                      className="mt-1.5 text-[13.5px] leading-relaxed text-[var(--text-muted)]"
                    >
                      {step.description[language]}
                    </p>
                  </div>
                </div>
              ) : (
                <div className="flex items-start gap-3">
                  <div
                    className="mt-0.5 flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-[var(--border-subtle)]"
                    style={{
                      backgroundColor: accent.iconBg,
                      color: accent.iconColor,
                    }}
                  >
                    {renderStepIcon(step.icon, 'w-5 h-5')}
                  </div>
                  <div className="min-w-0 flex-1">
                    <h2
                      id="hint-tour-title"
                      className="text-[16px] font-bold tracking-tight text-[var(--text-primary)] leading-snug"
                    >
                      {step.title[language]}
                    </h2>
                    <p
                      id="hint-tour-desc"
                      className="mt-1 text-[13px] leading-relaxed text-[var(--text-muted)]"
                    >
                      {step.description[language]}
                    </p>
                  </div>
                </div>
              )}

              {/* Highlights list */}
              <ul
                className={cn(
                  'mt-4 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]/80',
                  isWelcome ? 'p-3.5 grid gap-2.5' : 'p-3 space-y-2'
                )}
              >
                {step.highlights.map((item, idx) => (
                  <li
                    key={idx}
                    className="flex items-start gap-2.5 text-[12.5px] leading-relaxed text-[var(--text-primary)]"
                  >
                    <span
                      aria-hidden="true"
                      className="mt-2 h-1.5 w-1.5 shrink-0 rounded-full"
                      style={{ backgroundColor: accent.bulletColor }}
                    />
                    <span className="flex-1 min-w-0">
                      {item[language]}
                      {item.kbd && (
                        <>
                          {' '}
                          <kbd
                            dir="ltr"
                            className="inline-flex items-center rounded-md border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-1.5 py-0.5 text-[10.5px] font-semibold font-mono text-[var(--text-primary)] shadow-[0_1px_0_var(--border-subtle)] align-baseline"
                          >
                            {item.kbd}
                          </kbd>
                        </>
                      )}
                    </span>
                  </li>
                ))}
              </ul>

              {step.tip && (
                <p className="mt-3 text-[11.5px] leading-relaxed text-[var(--text-muted)] px-1">
                  {step.tip[language]}
                </p>
              )}
            </div>

            {/* Footer: Progress dots + Navigation actions */}
            <div className="mt-5 pt-3.5 border-t border-[var(--border-subtle)] flex flex-col gap-3">
              {/* Progress Dots & Keyboard Hint */}
              <div className="flex items-center justify-between gap-3">
                <div
                  className="flex items-center gap-1.5"
                  role="tablist"
                  aria-label={language === 'ar' ? 'خطوات الجولة' : 'Tour steps'}
                >
                  {TOUR_STEPS.map((s, idx) => {
                    const active = idx === stepIndex;
                    const visited = idx < stepIndex;
                    return (
                      <button
                        key={s.id}
                        type="button"
                        role="tab"
                        aria-selected={active}
                        aria-label={
                          language === 'ar'
                            ? `الخطوة ${idx + 1}: ${s.title.ar}`
                            : `Step ${idx + 1}: ${s.title.en}`
                        }
                        onClick={() => goToStep(idx)}
                        className={cn(
                          'h-2 rounded-full transition-all duration-200 focus:outline-none focus-visible:ring-2 focus-visible:ring-[var(--brand-primary)]',
                          active ? 'w-6' : 'w-2 hover:opacity-80'
                        )}
                        style={{
                          backgroundColor: active
                            ? 'var(--brand-primary)'
                            : visited
                              ? 'var(--brand-secondary)'
                              : 'var(--border-subtle)',
                        }}
                      />
                    );
                  })}
                </div>

                <span className="hidden sm:inline-flex items-center gap-1 text-[10.5px] text-[var(--text-muted)]">
                  <kbd
                    dir="ltr"
                    className="rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-1 py-0.5 font-mono text-[10px]"
                  >
                    ←→
                  </kbd>
                  <span>{language === 'ar' ? 'للتنقل' : 'Navigate'}</span>
                </span>
              </div>

              {/* Action Buttons */}
              <div className="flex items-center justify-between gap-2">
                <button
                  type="button"
                  onClick={closeTour}
                  className="px-2.5 py-2 rounded-xl text-xs font-semibold text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-canvas)] transition-colors"
                >
                  {language === 'ar' ? 'تخطي' : 'Skip'}
                </button>

                <div className="flex items-center gap-2">
                  {!isFirst && (
                    <button
                      type="button"
                      onClick={handlePrev}
                      className="inline-flex items-center gap-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 text-xs font-semibold text-[var(--text-primary)] hover:bg-[var(--bg-canvas)] transition-colors"
                    >
                      <PrevIcon className="w-3.5 h-3.5" />
                      <span>{language === 'ar' ? 'السابق' : 'Prev'}</span>
                    </button>
                  )}

                  <button
                    type="button"
                    onClick={handleNext}
                    className="inline-flex items-center gap-1.5 rounded-xl px-4 py-2 text-xs font-semibold bg-[var(--color-primary,var(--brand-primary))] text-[var(--color-primary-foreground,#FFFFFF)] shadow-sm hover:opacity-95 active:scale-[0.98] transition-all"
                  >
                    <span>{primaryLabel}</span>
                    {!isLast && <NextIcon className="w-3.5 h-3.5" />}
                  </button>
                </div>
              </div>
            </div>
          </div>
        </section>
      </div>
    </>
  );
};
