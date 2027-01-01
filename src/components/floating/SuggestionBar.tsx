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
  segmented?: boolean;
  code_detected?: boolean;
}

export const SuggestionBar: React.FC = () => {
  const { language } = useAppStore();
  const t = getTranslations(language);

  const [items, setItems] = useState<SuggestionItem[]>([]);
  const [activeIndex, setActiveIndex] = useState(0);

  const applyPayload = (payload: LiveSuggestionsPayload) => {
    const next: SuggestionItem[] = (payload.suggestions ?? []).slice(0, 5).map((text, idx) => ({
      index: idx + 1,
      text,
      kind: payload.segmented
        ? 'segmentation'
        : payload.code_detected
        ? 'code'
        : 'completion',
    }));
    setItems(next);
    setActiveIndex(0);
  };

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
      className="w-screen h-screen flex items-center justify-center px-2 bg-transparent"
    >
      <div className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xl text-[var(--text-primary)] max-w-full overflow-x-auto">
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
            className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-md bg-[var(--brand-primary)]/15 text-[var(--brand-primary)] text-[10px] font-bold shrink-0"
          >
            <SplitSquareHorizontal className="w-3 h-3" />
            {t.floating.segmentationBadge}
          </span>
        )}

        <div className="h-4 w-px bg-[var(--border-subtle)] shrink-0" />

        {items.map((item, idx) => (
          <button
            key={`${item.index}-${item.text}`}
            type="button"
            onMouseDown={(e) => {
              e.preventDefault();
              setActiveIndex(idx);
              void handleSelect(item.text);
            }}
            className={cn(
              'inline-flex items-center gap-1.5 px-2 py-1 rounded-lg text-xs font-semibold whitespace-nowrap transition-colors cursor-pointer',
              idx === activeIndex
                ? 'bg-[var(--brand-primary)] text-white shadow-sm'
                : 'hover:bg-slate-500/10'
            )}
          >
            <kbd
              className={cn(
                'text-[10px] font-mono px-1 rounded',
                idx === activeIndex
                  ? 'bg-white/20 text-white'
                  : 'bg-slate-500/15 text-[var(--text-muted)]'
              )}
            >
              {idx === 0 ? 'Tab' : idx + 1}
            </kbd>
            <span dir="auto">{item.text}</span>
          </button>
        ))}
      </div>
    </div>
  );
};
