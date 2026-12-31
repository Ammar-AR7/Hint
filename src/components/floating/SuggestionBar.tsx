import React, { useEffect, useState } from 'react';
import { Code2, SplitSquareHorizontal } from 'lucide-react';
import { cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import { MOCK_SUGGESTIONS, getTypingSuggestions } from '@/hooks/useHintIpc';
import type { SuggestionItem } from '@/types';

export const SuggestionBar: React.FC = () => {
  const { language } = useAppStore();
  const t = getTranslations(language);

  const [items, setItems] = useState<SuggestionItem[]>(MOCK_SUGGESTIONS.slice(0, 5));
  const [activeIndex, setActiveIndex] = useState(0);

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const prefix = params.get('q') ?? '';
    if (prefix) {
      getTypingSuggestions(prefix).then((res) => {
        if (res.length > 0) setItems(res.slice(0, 5));
      });
    }
  }, []);

  const hasSegmentation = items.some((i) => i.kind === 'segmentation');
  const hasCode = items.some((i) => i.kind === 'code');

  return (
    <div
      dir={language === 'ar' ? 'rtl' : 'ltr'}
      className="w-screen h-screen flex items-center justify-center px-2 bg-transparent"
    >
      <div className="inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-xl border border-[var(--surface-border,#E5E0D5)] bg-[var(--surface-card,#FFFFFF)]/95 backdrop-blur-xl shadow-xl text-[var(--foreground,#1F2933)] max-w-full overflow-x-auto">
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

        <div className="h-4 w-px bg-[var(--surface-border,#E5E0D5)] shrink-0" />

        {items.map((item, idx) => (
          <button
            key={`${item.index}-${item.text}`}
            type="button"
            onClick={() => setActiveIndex(idx)}
            className={cn(
              'inline-flex items-center gap-1.5 px-2 py-1 rounded-lg text-xs font-semibold whitespace-nowrap transition-colors',
              idx === activeIndex
                ? 'bg-[var(--primary-color,#2B4C6F)] text-white shadow-sm'
                : 'hover:bg-slate-500/10'
            )}
          >
            <kbd
              className={cn(
                'text-[10px] font-mono px-1 rounded',
                idx === activeIndex
                  ? 'bg-white/20 text-white'
                  : 'bg-slate-500/15 text-[var(--muted-text,#52606D)]'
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
