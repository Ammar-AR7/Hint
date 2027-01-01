import React, { useEffect, useState } from 'react';
import { Code2, SplitSquareHorizontal } from 'lucide-react';
import { cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { isTauriRuntime, getTypingSuggestions } from '@/hooks/useHintIpc';
import type { SuggestionItem } from '@/types';

interface LiveSuggestionsPayload {
  input: string;
  suggestions: string[];
  active_index?: number;
  segmented?: boolean;
  code_detected?: boolean;
}

export const SuggestionBar: React.FC = () => {
  const { language } = useAppStore();
  const t = getTranslations(language);

  const [items, setItems] = useState<SuggestionItem[]>([]);
  const [activeIndex, setActiveIndex] = useState(0);

  const applyPayload = (payload: LiveSuggestionsPayload) => {
    const rawList = (payload.suggestions ?? []).slice(0, 5);
    const next: SuggestionItem[] = rawList.map((text, idx) => ({
      index: idx + 1,
      text,
      kind: payload.segmented
        ? 'segmentation'
        : payload.code_detected
        ? 'code'
        : 'completion',
    }));
    setItems(next);
    const idx =
      typeof payload.active_index === 'number' && payload.active_index >= 0
        ? Math.min(payload.active_index, Math.max(0, next.length - 1))
        : 0;
    setActiveIndex(idx);
  };

  useEffect(() => {
    const html = document.documentElement;
    const body = document.body;
    const root = document.getElementById('root');
    html.setAttribute('data-transparent-window', 'true');
    html.classList.add('hint-overlay');
    html.style.background = 'transparent';
    html.style.overflow = 'hidden';
    body.style.background = 'transparent';
    body.style.overflow = 'hidden';
    if (root) {
      root.style.background = 'transparent';
      root.style.overflow = 'hidden';
    }
    return () => {
      html.removeAttribute('data-transparent-window');
    };
  }, []);

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const prefix = params.get('q') ?? '';
    if (prefix) {
      getTypingSuggestions(prefix).then((res) => {
        if (res.length > 0) setItems(res.slice(0, 5));
      });
    }

    (window as unknown as { __hintSuggestions?: (p: LiveSuggestionsPayload) => void }).__hintSuggestions =
      (payload: LiveSuggestionsPayload) => applyPayload(payload);

    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    void listen<LiveSuggestionsPayload>('hint://typing-suggestions', (event) => {
      if (event.payload) applyPayload(event.payload);
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      if (unlisten) unlisten();
      delete (window as unknown as { __hintSuggestions?: (p: LiveSuggestionsPayload) => void })
        .__hintSuggestions;
    };
  }, []);

  const handleSelect = async (text: string) => {
    setItems([]);
    setActiveIndex(0);
    if (isTauriRuntime()) {
      try {
        await invoke('accept_typing_suggestion', { text });
      } catch {
        // ignore
      }
    }
  };

  if (items.length === 0) return null;

  const hasSegmentation = items.some((i) => i.kind === 'segmentation');
  const hasCode = items.some((i) => i.kind === 'code');

  return (
    <div
      dir={language === 'ar' ? 'rtl' : 'ltr'}
      style={{ background: 'transparent' }}
      className="w-screen h-screen flex items-center justify-center p-1.5 bg-transparent overflow-hidden"
    >
      <div className="inline-flex items-center gap-1 px-2 py-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-md text-[var(--text-primary)] max-w-full overflow-hidden">
        {hasCode && (
          <span
            title={t.floating.codeAwareBadge}
            className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-md bg-[var(--brand-secondary)]/15 text-[var(--brand-secondary)] text-[10px] font-bold shrink-0"
          >
            <Code2 className="w-3 h-3" />
            {t.floating.codeAwareBadge}
          </span>
        )}
        {hasSegmentation && (
          <span
            title={t.floating.segmentationBadge}
            className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-md bg-[var(--primary-soft)] text-[var(--brand-primary)] text-[10px] font-bold shrink-0"
          >
            <SplitSquareHorizontal className="w-3 h-3" />
            {t.floating.segmentationBadge}
          </span>
        )}

        {(hasCode || hasSegmentation) && (
          <div className="h-4 w-px bg-[var(--border-subtle)] shrink-0" />
        )}

        {items.map((item, idx) => {
          const isActive = idx === activeIndex;
          return (
            <button
              key={`${item.index}-${item.text}`}
              type="button"
              onMouseDown={(e) => {
                e.preventDefault();
                e.stopPropagation();
                setActiveIndex(idx);
                void handleSelect(item.text);
              }}
              className={cn(
                'inline-flex items-center gap-1.5 px-2 py-1 rounded-lg text-xs font-semibold whitespace-nowrap transition-colors cursor-pointer',
                isActive
                  ? 'bg-[var(--brand-primary)] text-[var(--color-primary-foreground)] shadow-sm'
                  : 'text-[var(--text-primary)] hover:bg-[var(--primary-soft)]'
              )}
            >
              <kbd
                className={cn(
                  'text-[9px] font-mono px-1 py-0.2 rounded leading-tight',
                  isActive
                    ? 'bg-black/20 text-[var(--color-primary-foreground)]'
                    : 'bg-slate-500/15 text-[var(--text-muted)]'
                )}
              >
                {isActive ? 'Tab' : `Alt+${idx + 1}`}
              </kbd>
              <span dir="auto">{item.text}</span>
            </button>
          );
        })}

        {items.length > 1 && (
          <span
            title={
              language === 'ar'
                ? 'تنقل بين الاقتراحات بـ Alt+←→ ثم اضغط Tab أو Alt+رقم'
                : 'Navigate with Alt+←→, accept with Tab or Alt+1..5'
            }
            className="ms-0.5 ps-1.5 border-s border-[var(--border-subtle)] text-[9px] font-mono text-[var(--text-muted)] shrink-0"
          >
            Alt+←→
          </span>
        )}
      </div>
    </div>
  );
};
