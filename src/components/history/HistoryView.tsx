import React, { useMemo, useState } from 'react';
import {
  ArrowUpRight,
  Copy,
  History as HistoryIcon,
  Search,
  Star,
  Trash2,
  Volume2,
} from 'lucide-react';
import { Badge, Button, Card, EmptyState, Input, Modal, cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import {
  clearHistoryBackend,
  deleteHistoryItemBackend,
  speakText,
  toggleHistoryFavoriteBackend,
  useTtsCapabilities,
} from '@/hooks/useHintIpc';
import type { HistorySource } from '@/types';

type HistoryFilter = 'all' | 'favorites' | HistorySource;

export const HistoryView: React.FC = () => {
  const {
    language,
    history,
    toggleHistoryFavorite,
    deleteHistoryItem,
    clearHistory,
    setPendingTranslatorText,
    setActiveTab,
    pushToast,
  } = useAppStore();
  const t = getTranslations(language);
  const ttsCaps = useTtsCapabilities();

  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState<HistoryFilter>('all');
  const [confirmClearOpen, setConfirmClearOpen] = useState(false);

  const sourceLabel = (src: HistorySource) => {
    switch (src) {
      case 'popup':
        return t.history.sourcePopup;
      case 'pane':
        return t.history.sourcePane;
      case 'ocr':
        return t.history.sourceOcr;
      case 'doc':
        return t.history.sourceDoc;
    }
  };

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return history.filter((item) => {
      // Document translations are excluded from "All" — visible only under their own tab if any legacy rows exist
      if (filter === 'all' && item.source === 'doc') return false;
      if (filter === 'favorites' && !item.isFavorite) return false;
      if (filter !== 'all' && filter !== 'favorites' && item.source !== filter) {
        return false;
      }
      if (!q) return true;
      return (
        item.sourceText.toLowerCase().includes(q) ||
        item.translatedText.toLowerCase().includes(q)
      );
    });
  }, [history, filter, query]);

  const filterScopeItems = useMemo(() => {
    return history.filter((item) => {
      if (filter === 'all') return true;
      if (filter === 'favorites') return item.isFavorite;
      return item.source === filter;
    });
  }, [history, filter]);

  const clearButtonLabel = useMemo(() => {
    if (filter === 'all') return t.history.clearHistory;
    const lbl =
      filter === 'favorites'
        ? t.history.filterFavorites
        : sourceLabel(filter);
    return language === 'ar' ? `مسح: ${lbl}` : `Clear: ${lbl}`;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [filter, language, t]);

  const handleCopy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      pushToast(t.common.copied, 'success');
    } catch {
      pushToast(t.common.copied, 'info');
    }
  };

  const filters: Array<[HistoryFilter, string]> = [
    ['all', t.history.filterAll],
    ['favorites', t.history.filterFavorites],
    ['popup', t.history.sourcePopup],
    ['pane', t.history.sourcePane],
    ['ocr', t.history.sourceOcr],
    ['doc', t.history.sourceDoc],
  ];

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-xl font-extrabold">{t.history.title}</h2>
          <p className="text-xs text-[var(--muted-text,#52606D)] mt-0.5">
            {t.history.subtitle}
          </p>
        </div>

        <Button
          size="sm"
          variant="danger"
          disabled={filterScopeItems.length === 0}
          onClick={() => setConfirmClearOpen(true)}
        >
          <Trash2 className="w-3.5 h-3.5" />
          {clearButtonLabel}
        </Button>
      </div>

      {/* Search + Filters */}
      <Card className="p-4 space-y-3">
        <div className="relative">
          <Search className="w-4 h-4 text-[var(--muted-text,#52606D)] absolute top-3 start-3.5 pointer-events-none" />
          <Input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t.history.searchPlaceholder}
            className="ps-10"
          />
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          {filters.map(([id, label]) => (
            <button
              key={id}
              type="button"
              onClick={() => setFilter(id)}
              className={cn(
                'px-3 py-1 rounded-full text-xs font-semibold border transition-colors',
                filter === id
                  ? 'bg-[var(--primary-color,#2B4C6F)] text-white border-[var(--primary-color,#2B4C6F)]'
                  : 'border-[var(--surface-border,#E5E0D5)] text-[var(--muted-text,#52606D)] hover:bg-slate-500/10'
              )}
            >
              {label}
            </button>
          ))}
        </div>
      </Card>

      {/* Rows */}
      {filtered.length === 0 ? (
        <EmptyState
          icon={HistoryIcon}
          title={t.history.emptyTitle}
          description={t.history.emptyDesc}
        />
      ) : (
        <div className="space-y-2.5">
          {filtered.map((item) => (
            <Card key={item.id} className="p-4 space-y-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <Badge variant="primary">{sourceLabel(item.source)}</Badge>
                  <Badge variant="neutral">
                    {item.sourceLang.toUpperCase()} → {item.targetLang.toUpperCase()}
                  </Badge>
                  <span className="text-[11px] font-mono text-[var(--muted-text,#52606D)]">
                    {item.engineUsed}
                  </span>
                </div>
                <span className="text-[11px] text-[var(--muted-text,#52606D)] tabular-nums">
                  {new Date(item.createdAt).toLocaleString(
                    language === 'ar' ? 'ar-SA' : 'en-US'
                  )}
                </span>
              </div>

              <div className="grid grid-cols-1 md:grid-cols-2 gap-3 text-sm">
                <p dir="auto" className="text-[var(--muted-text,#52606D)] select-text">
                  {item.sourceText}
                </p>
                <p dir="auto" className="font-semibold select-text">
                  {item.translatedText}
                </p>
              </div>

              <div className="flex flex-wrap items-center justify-end gap-1 pt-2 border-t border-[var(--surface-border,#E5E0D5)]">
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => handleCopy(item.translatedText)}
                  title={t.common.copy}
                >
                  <Copy className="w-3.5 h-3.5" />
                </Button>
                {(item.targetLang === 'ar' ? ttsCaps.hasArabic : ttsCaps.hasEnglish) && (
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => void speakText(item.translatedText, item.targetLang)}
                    title={t.common.speak}
                  >
                    <Volume2 className="w-3.5 h-3.5" />
                  </Button>
                )}
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    toggleHistoryFavorite(item.id);
                    void toggleHistoryFavoriteBackend(item.id);
                  }}
                  title={item.isFavorite ? t.common.unfavorite : t.common.favorite}
                >
                  <Star
                    className={cn(
                      'w-3.5 h-3.5',
                      item.isFavorite && 'fill-[var(--brand-accent)] text-[var(--brand-accent)]'
                    )}
                  />
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    setPendingTranslatorText(item.sourceText);
                    setActiveTab('translator');
                  }}
                  title={t.history.openInTranslator}
                >
                  <ArrowUpRight className="w-3.5 h-3.5" />
                  <span className="hidden sm:inline">{t.history.openInTranslator}</span>
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    deleteHistoryItem(item.id);
                    void deleteHistoryItemBackend(item.id);
                  }}
                  title={t.common.delete}
                  className="hover:text-rose-500"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </Button>
              </div>
            </Card>
          ))}
        </div>
      )}

      {/* Clear History Confirmation Modal */}
      <Modal
        open={confirmClearOpen}
        onClose={() => setConfirmClearOpen(false)}
        title={t.history.clearConfirmTitle}
        description={t.history.clearConfirmDesc}
        size="sm"
        footer={
          <>
            <Button variant="ghost" onClick={() => setConfirmClearOpen(false)}>
              {t.common.cancel}
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                clearHistory(filter);
                void clearHistoryBackend(false, filter);
                setConfirmClearOpen(false);
                pushToast(clearButtonLabel, 'info');
              }}
            >
              {clearButtonLabel}
            </Button>
          </>
        }
      >
        <p className="text-xs text-[var(--muted-text,#52606D)]">
          {filterScopeItems.length}{' '}
          {language === 'ar'
            ? filter === 'all'
              ? 'عنصر سيتم حذفه من السجل بالكامل.'
              : 'عنصر سيتم حذفه من هذا الفلتر فقط.'
            : filter === 'all'
              ? 'items will be removed from all history.'
              : 'items will be removed from this filter only.'}
        </p>
      </Modal>
    </div>
  );
};
