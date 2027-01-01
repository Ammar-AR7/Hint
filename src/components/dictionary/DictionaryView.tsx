import React, { useEffect, useState } from 'react';
import {
  BookOpen,
  Layers,
  Search,
  Star,
  Volume2,
} from 'lucide-react';
import { Badge, Button, Card, EmptyState, Input, cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import { searchDictionary, speakText } from '@/hooks/useHintIpc';
import type { DictionaryFilter, DictionarySearchResponse } from '@/types';

const QUICK_SAMPLES = ['idle', 'run', 'hint', 'translate', 'AI', 'OS', 'PR', 'API', 'MRI'];

export const DictionaryView: React.FC = () => {
  const { language, pendingDictionaryQuery, setPendingDictionaryQuery, pushToast } =
    useAppStore();
  const t = getTranslations(language);

  const [query, setQuery] = useState('idle');
  const [filter, setFilter] = useState<DictionaryFilter>('all');
  const [result, setResult] = useState<DictionarySearchResponse | null>(null);
  const [favSet, setFavSet] = useState<Record<string, boolean>>({});

  useEffect(() => {
    if (pendingDictionaryQuery) {
      setQuery(pendingDictionaryQuery);
      setPendingDictionaryQuery('');
    }
  }, [pendingDictionaryQuery, setPendingDictionaryQuery]);

  useEffect(() => {
    let active = true;
    const timer = setTimeout(async () => {
      const res = await searchDictionary(query, filter);
      if (active) setResult(res);
    }, 80);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [query, filter]);

  const toggleFav = (key: string) => {
    setFavSet((prev) => {
      const next = !prev[key];
      pushToast(next ? t.common.favorite : t.common.unfavorite, 'success');
      return { ...prev, [key]: next };
    });
  };

  const hasAnyResult = Boolean(
    result?.dictionaryEntry ||
      result?.acronymEntry ||
      (result?.suggestions && result.suggestions.length > 0)
  );

  return (
    <div className="space-y-4">
      <div>
        <h2 className="text-xl font-extrabold">{t.dictionary.title}</h2>
        <p className="text-xs text-[var(--muted-text,#52606D)] mt-0.5">
          {t.dictionary.subtitle}
        </p>
      </div>

      {/* Search + Filter */}
      <Card className="p-4 space-y-3">
        <div className="flex flex-col sm:flex-row gap-3">
          <div className="relative flex-1">
            <Search className="w-4 h-4 text-[var(--muted-text,#52606D)] absolute top-3 start-3.5 pointer-events-none" />
            <Input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t.dictionary.searchPlaceholder}
              className="ps-10"
            />
          </div>

          <div className="flex items-center gap-1 p-1 rounded-xl border border-[var(--surface-border,#E5E0D5)] bg-slate-500/5 shrink-0">
            {(
              [
                ['all', t.dictionary.filterAll],
                ['dictionary', t.dictionary.filterDictionary],
                ['acronyms', t.dictionary.filterAcronyms],
              ] as Array<[DictionaryFilter, string]>
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                onClick={() => setFilter(id)}
                className={cn(
                  'px-3 py-1.5 rounded-lg text-xs font-semibold transition-colors',
                  filter === id
                    ? 'bg-[var(--primary-color,#2B4C6F)] text-white shadow-sm'
                    : 'text-[var(--muted-text,#52606D)] hover:text-[var(--foreground,#1F2933)]'
                )}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        {/* Quick samples */}
        <div className="flex flex-wrap items-center gap-1.5 text-xs">
          <span className="text-[var(--muted-text,#52606D)] me-1">
            {t.dictionary.quickSamples}
          </span>
          {QUICK_SAMPLES.map((sample) => (
            <button
              key={sample}
              type="button"
              onClick={() => setQuery(sample)}
              className={cn(
                'px-2.5 py-0.5 rounded-full border text-xs font-semibold transition-colors',
                query.toLowerCase() === sample.toLowerCase()
                  ? 'border-[var(--primary-color,#2B4C6F)] bg-[var(--primary-soft,rgba(43,76,111,0.10))] text-[var(--primary-color,#2B4C6F)]'
                  : 'border-[var(--surface-border,#E5E0D5)] hover:bg-slate-500/10'
              )}
            >
              {sample}
            </button>
          ))}
        </div>
      </Card>

      {/* VerbAce-style Rich Dictionary Card */}
      {result?.dictionaryEntry && (
        <Card className="p-5 space-y-5">
          <div className="flex flex-wrap items-start justify-between gap-3 border-b border-[var(--surface-border,#E5E0D5)] pb-4">
            <div className="space-y-1">
              <div className="flex items-center gap-3 flex-wrap">
                <h3 dir="ltr" className="text-2xl font-extrabold tracking-tight">
                  {result.dictionaryEntry.word}
                </h3>
                {result.dictionaryEntry.phonetic && (
                  <span
                    dir="ltr"
                    className="text-sm font-mono text-[var(--muted-text,#52606D)]"
                  >
                    {result.dictionaryEntry.phonetic}
                  </span>
                )}
              </div>

              {Array.isArray(result.dictionaryEntry.inflections) &&
                result.dictionaryEntry.inflections.length > 0 && (
                  <div className="flex flex-wrap items-center gap-1.5 pt-1">
                    <span className="text-[11px] font-semibold text-[var(--text-muted)]">
                      {t.dictionary.inflections}:
                    </span>
                    {result.dictionaryEntry.inflections.map((inf) => (
                      <Badge key={inf} variant="neutral">
                        {inf}
                      </Badge>
                    ))}
                  </div>
                )}
            </div>

            <div className="flex items-center gap-1.5">
              <Button
                size="sm"
                variant="outline"
                onClick={() => {
                  const isAr = /[\u0600-\u06FF]/.test(result.dictionaryEntry!.word);
                  void speakText(result.dictionaryEntry!.word, isAr ? 'ar' : 'en').then((ok) => {
                    if (!ok && isAr) {
                      pushToast(
                        'لا يوجد صوت عربي مثبّت في Windows حالياً. أضفه من: الإعدادات ← الوقت واللغة ← الكلام ← إدارة الأصوات.',
                        'warning'
                      );
                    }
                  });
                }}
              >
                <Volume2 className="w-3.5 h-3.5" />
                {t.common.speak}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => toggleFav(`dict:${result.dictionaryEntry!.word}`)}
              >
                <Star
                  className={cn(
                    'w-4 h-4',
                    favSet[`dict:${result.dictionaryEntry.word}`] &&
                      'fill-[var(--brand-accent)] text-[var(--brand-accent)]'
                  )}
                />
              </Button>
            </div>
          </div>

          {/* Exact matches grouped by POS */}
          <div className="space-y-3">
            <h4 className="text-xs font-bold uppercase tracking-wider text-[var(--muted-text,#52606D)]">
              {t.dictionary.exactMatches}
            </h4>
            <div className="space-y-3">
              {result.dictionaryEntry.exactSenses.map((sense, idx) => (
                <div
                  key={`${sense.pos}-${idx}`}
                  className="p-3.5 rounded-xl border border-[var(--surface-border,#E5E0D5)] bg-slate-500/5 space-y-2"
                >
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge variant="primary">[{sense.pos}]</Badge>
                    <span className="text-sm font-bold">{sense.arTranslation}</span>
                  </div>
                  <p dir="ltr" className="text-xs text-[var(--muted-text,#52606D)]">
                    {sense.enDefinition}
                  </p>
                  {sense.exampleEn && (
                    <div className="pt-1.5 border-t border-[var(--surface-border,#E5E0D5)]/70 space-y-0.5 text-xs">
                      <p dir="ltr" className="italic text-[var(--foreground,#1F2933)]/80">
                        “{sense.exampleEn}”
                      </p>
                      {sense.exampleAr && (
                        <p dir="rtl" className="text-[var(--muted-text,#52606D)]">
                          {sense.exampleAr}
                        </p>
                      )}
                    </div>
                  )}
                </div>
              ))}
            </div>
          </div>

          {/* Partial matches & collocations */}
          <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
            {result.dictionaryEntry.partialMatches.length > 0 && (
              <div className="space-y-2">
                <h4 className="text-xs font-bold text-[var(--muted-text,#52606D)]">
                  {t.dictionary.partialMatches}
                </h4>
                <div className="space-y-1.5">
                  {result.dictionaryEntry.partialMatches.map((pm) => (
                    <button
                      key={pm.term}
                      type="button"
                      onClick={() => setQuery(pm.term)}
                      className="w-full flex items-center justify-between gap-2 px-3 py-2 rounded-xl border border-[var(--border-subtle)] hover:bg-slate-500/10 text-xs text-start transition-colors"
                    >
                      <span dir="auto" className="font-semibold">
                        {pm.term}
                        {pm.pos && (
                          <span className="text-[var(--text-muted)] ms-1">
                            [{pm.pos}]
                          </span>
                        )}
                      </span>
                      <span dir="auto" className="text-[var(--text-muted)] truncate">
                        {pm.arTranslation}
                      </span>
                    </button>
                  ))}
                </div>
              </div>
            )}

            {result.dictionaryEntry.collocations.length > 0 && (
              <div className="space-y-2">
                <h4 className="text-xs font-bold text-[var(--muted-text,#52606D)]">
                  {t.dictionary.collocations}
                </h4>
                <div className="space-y-1.5">
                  {result.dictionaryEntry.collocations.map((col) => (
                    <div
                      key={col.phrase}
                      className="flex items-center justify-between gap-2 px-3 py-2 rounded-xl border border-[var(--surface-border,#E5E0D5)] text-xs"
                    >
                      <span dir="ltr" className="font-semibold">
                        {col.phrase}
                      </span>
                      <span className="text-[var(--muted-text,#52606D)]">
                        {col.arTranslation}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        </Card>
      )}

      {/* Multi-domain Acronym Card */}
      {result?.acronymEntry && (
        <Card className="p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--surface-border,#E5E0D5)] pb-3">
            <div className="flex items-center gap-3">
              <div className="px-3 py-1.5 rounded-xl bg-[var(--primary-soft,rgba(43,76,111,0.10))] text-[var(--primary-color,#2B4C6F)] font-extrabold text-lg tracking-wider">
                {result.acronymEntry.acronym}
              </div>
              <div>
                <h3 className="text-sm font-bold">{t.dictionary.acronymsTitle}</h3>
                <p className="text-xs text-[var(--muted-text,#52606D)]">
                  {t.dictionary.multiDomainHint} ({result.acronymEntry.meanings.length})
                </p>
              </div>
            </div>

            <div className="flex items-center gap-1.5">
              <Button
                size="sm"
                variant="outline"
                onClick={() => speakText(result.acronymEntry!.acronym, 'en')}
              >
                <Volume2 className="w-3.5 h-3.5" />
                {t.common.speak}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => toggleFav(`acr:${result.acronymEntry!.acronym}`)}
              >
                <Star
                  className={cn(
                    'w-4 h-4',
                    favSet[`acr:${result.acronymEntry.acronym}`] &&
                      'fill-[var(--brand-accent)] text-[var(--brand-accent)]'
                  )}
                />
              </Button>
            </div>
          </div>

          <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
            {result.acronymEntry.meanings.map((m, i) => (
              <div
                key={`${m.domain}-${i}`}
                className="p-3.5 rounded-xl border border-[var(--surface-border,#E5E0D5)] bg-slate-500/5 space-y-1.5"
              >
                <div className="flex items-center justify-between gap-2">
                  <Badge variant="success">
                    <Layers className="w-3 h-3" />
                    {language === 'ar' ? m.domainAr : m.domain}
                  </Badge>
                </div>
                <p dir="ltr" className="text-sm font-bold">
                  {m.fullForm}
                </p>
                <p className="text-sm text-[var(--primary-color)] font-semibold">
                  {m.arTranslation}
                </p>
                {m.descriptionAr && (
                  <p className="text-xs text-[var(--muted-text,#52606D)] leading-relaxed">
                    {language === 'ar' ? m.descriptionAr : m.descriptionEn ?? m.descriptionAr}
                  </p>
                )}
              </div>
            ))}
          </div>
        </Card>
      )}

      {/* Partial / Suggested Matches when no exact entry found */}
      {!result?.dictionaryEntry &&
        result?.suggestions &&
        result.suggestions.length > 0 && (
          <Card className="p-4 space-y-3">
            <h4 className="text-xs font-bold text-[var(--text-muted)]">
              {t.dictionary.partialMatches}
            </h4>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
              {result.suggestions.map((sug) => (
                <button
                  key={`${sug.kind}-${sug.term}`}
                  type="button"
                  onClick={() => setQuery(sug.term)}
                  className="flex items-center justify-between gap-2 px-3 py-2 rounded-xl border border-[var(--border-subtle)] hover:bg-slate-500/10 text-xs text-start transition-colors"
                >
                  <span dir="auto" className="font-bold">
                    {sug.term}
                  </span>
                  <span dir="auto" className="text-[var(--text-muted)] truncate">
                    {sug.previewAr}
                  </span>
                </button>
              ))}
            </div>
          </Card>
        )}

      {/* Empty / No results */}
      {!query.trim() && (
        <EmptyState
          icon={BookOpen}
          title={t.dictionary.emptyTitle}
          description={t.dictionary.emptyDesc}
        />
      )}

      {query.trim() && !hasAnyResult && (
        <EmptyState
          icon={Search}
          title={t.dictionary.noResultsTitle}
          description={t.dictionary.noResultsDesc}
        />
      )}
    </div>
  );
};
