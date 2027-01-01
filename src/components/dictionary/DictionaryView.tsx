import React, { useEffect, useMemo, useState } from 'react';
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
import type {
  DictionaryFilter,
  DictionaryMatchItem,
  DictionarySearchResponse,
  DictionarySense,
} from '@/types';

const QUICK_SAMPLES = ['idle', 'run', 'hint', 'translate', 'AI', 'OS', 'PR', 'API', 'MRI'];

function stripPlaceholderDefinition(def?: string): string {
  if (!def) return '';
  const trimmed = def.trim();
  if (/^FreeDict\s+(Arabic[–-]English|English[–-]Arabic)\s+Lexicon/i.test(trimmed)) {
    return '';
  }
  return trimmed;
}

export const DictionaryView: React.FC = () => {
  const { language, pendingDictionaryQuery, setPendingDictionaryQuery, pushToast } =
    useAppStore();
  const t = getTranslations(language);

  const [query, setQuery] = useState('');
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

  // Group exact senses cleanly by POS badge (VerbAce-style)
  const groupedSenses = useMemo(() => {
    const senses = result?.dictionaryEntry?.exactSenses ?? [];
    const map = new Map<string, DictionarySense[]>();
    for (const s of senses) {
      const key = s.pos || 'dict';
      const arr = map.get(key) ?? [];
      arr.push({
        ...s,
        enDefinition: stripPlaceholderDefinition(s.enDefinition),
      });
      map.set(key, arr);
    }
    return Array.from(map.entries());
  }, [result?.dictionaryEntry]);

  // Compound words / multi-word expressions (deduped)
  const compoundItems = useMemo<DictionaryMatchItem[]>(() => {
    const seen = new Set<string>();
    const out: DictionaryMatchItem[] = [];
    const pushItem = (item: DictionaryMatchItem) => {
      const key = item.term.trim().toLowerCase();
      if (!key || seen.has(key)) return;
      seen.add(key);
      out.push(item);
    };
    for (const c of result?.compoundMatches ?? []) pushItem(c);
    for (const col of result?.dictionaryEntry?.collocations ?? []) {
      pushItem({ term: col.phrase, arTranslation: col.arTranslation });
    }
    return out;
  }, [result?.compoundMatches, result?.dictionaryEntry?.collocations]);

  // Single-word / compact partial matches
  const partialItems = useMemo<DictionaryMatchItem[]>(() => {
    if (result?.partialMatches && result.partialMatches.length > 0) {
      return result.partialMatches;
    }
    return result?.dictionaryEntry?.partialMatches ?? [];
  }, [result?.partialMatches, result?.dictionaryEntry?.partialMatches]);

  const hasAnyResult = Boolean(
    result?.dictionaryEntry ||
      result?.acronymEntry ||
      compoundItems.length > 0 ||
      partialItems.length > 0 ||
      (result?.suggestions && result.suggestions.length > 0)
  );

  return (
    <div className="space-y-4">
      <div>
        <h2 className="text-xl font-extrabold">{t.dictionary.title}</h2>
        <p className="text-xs text-[var(--text-muted)] mt-0.5">
          {t.dictionary.subtitle}
        </p>
      </div>

      {/* Search + Filter */}
      <Card className="p-4 space-y-3">
        <div className="flex flex-col sm:flex-row gap-3">
          <div className="relative flex-1">
            <Search className="w-4 h-4 text-[var(--text-muted)] absolute top-3 start-3.5 pointer-events-none" />
            <Input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={t.dictionary.searchPlaceholder}
              className="ps-10"
            />
          </div>

          <div className="flex items-center gap-1 p-1 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 shrink-0">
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
                    ? 'bg-[var(--brand-primary)] text-white shadow-sm'
                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                )}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        {/* Quick samples */}
        <div className="flex flex-wrap items-center gap-1.5 text-xs">
          <span className="text-[var(--text-muted)] me-1">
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
                  ? 'border-[var(--brand-primary)] bg-[var(--primary-soft)] text-[var(--brand-primary)]'
                  : 'border-[var(--border-subtle)] hover:bg-slate-500/10'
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
          <div className="flex flex-wrap items-start justify-between gap-3 border-b border-[var(--border-subtle)] pb-4">
            <div className="space-y-1.5">
              <div className="flex items-center gap-3 flex-wrap">
                <h3 dir="auto" className="text-2xl font-extrabold tracking-tight">
                  {result.dictionaryEntry.word}
                </h3>
                {result.dictionaryEntry.phonetic && (
                  <span
                    dir="ltr"
                    className="text-sm font-mono px-2 py-0.5 rounded-lg bg-slate-500/10 text-[var(--text-muted)]"
                  >
                    {result.dictionaryEntry.phonetic}
                  </span>
                )}
              </div>

              {Array.isArray(result.dictionaryEntry.inflections) &&
                result.dictionaryEntry.inflections.length > 0 && (
                  <div className="flex flex-wrap items-center gap-1.5 pt-0.5">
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

          {/* Exact matches grouped cleanly by POS */}
          <div className="space-y-3">
            <h4 className="text-xs font-bold uppercase tracking-wider text-[var(--text-muted)]">
              {t.dictionary.exactMatches}
            </h4>
            <div className="space-y-3">
              {groupedSenses.map(([pos, senses]) => (
                <div
                  key={pos}
                  className="p-3.5 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 space-y-2.5"
                >
                  <div className="flex items-center gap-2">
                    <Badge variant="primary">[{pos}]</Badge>
                    {senses.length > 1 && (
                      <span className="text-[11px] text-[var(--text-muted)] tabular-nums">
                        ({senses.length})
                      </span>
                    )}
                  </div>
                  <div className="space-y-2.5 divide-y divide-[var(--border-subtle)]/60">
                    {senses.map((sense, idx) => (
                      <div key={`${pos}-${idx}`} className={cn(idx > 0 && 'pt-2.5', 'space-y-1')}>
                        <p dir="auto" className="text-sm font-bold leading-relaxed">
                          {sense.arTranslation}
                        </p>
                        {sense.enDefinition && (
                          <p dir="ltr" className="text-xs text-[var(--text-muted)] leading-relaxed">
                            {sense.enDefinition}
                          </p>
                        )}
                        {sense.exampleEn && (
                          <div className="pt-1 space-y-0.5 text-xs">
                            <p dir="ltr" className="italic text-[var(--text-primary)]/80">
                              “{sense.exampleEn}”
                            </p>
                            {sense.exampleAr && (
                              <p dir="rtl" className="text-[var(--text-muted)]">
                                {sense.exampleAr}
                              </p>
                            )}
                          </div>
                        )}
                      </div>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          </div>

          {/* Compound Words & Phrases */}
          {compoundItems.length > 0 && (
            <div className="space-y-2 pt-1 border-t border-[var(--border-subtle)]">
              <h4 className="text-xs font-bold text-[var(--text-muted)] pt-3">
                {t.dictionary.compoundWords}
              </h4>
              <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
                {compoundItems.map((item) => (
                  <button
                    key={item.term}
                    type="button"
                    onClick={() => setQuery(item.term)}
                    title={item.enDefinition || item.arTranslation || item.term}
                    className="flex items-center justify-between gap-2 px-3 py-2 rounded-xl border border-[var(--border-subtle)] hover:bg-slate-500/10 hover:border-[var(--brand-primary)]/40 text-xs text-start transition-colors"
                  >
                    <span dir="auto" className="font-semibold shrink-0">
                      {item.term}
                      {item.pos && (
                        <span className="text-[10px] font-mono text-[var(--text-muted)] ms-1">
                          [{item.pos}]
                        </span>
                      )}
                    </span>
                    {item.arTranslation && (
                      <span dir="auto" className="text-[var(--text-muted)] truncate">
                        {item.arTranslation}
                      </span>
                    )}
                  </button>
                ))}
              </div>
            </div>
          )}

          {/* Partial Matches as compact wrapped inline chips */}
          {partialItems.length > 0 && (
            <div className="space-y-2 pt-1 border-t border-[var(--border-subtle)]">
              <h4 className="text-xs font-bold text-[var(--text-muted)] pt-3">
                {t.dictionary.partialMatches}
              </h4>
              <div className="flex flex-wrap gap-2">
                {partialItems.map((pm) => {
                  const tooltip = [pm.term, pm.arTranslation, pm.enDefinition]
                    .filter(Boolean)
                    .join(' • ');
                  return (
                    <button
                      key={pm.term}
                      type="button"
                      onClick={() => setQuery(pm.term)}
                      title={tooltip}
                      className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full border border-[var(--border-subtle)] bg-slate-500/5 hover:bg-[var(--primary-soft)] hover:border-[var(--brand-primary)]/40 hover:text-[var(--brand-primary)] text-xs font-semibold transition-colors max-w-full"
                    >
                      <span dir="auto" className="truncate">
                        {pm.term}
                      </span>
                      {pm.pos && (
                        <span className="text-[10px] font-mono text-[var(--text-muted)]">
                          [{pm.pos}]
                        </span>
                      )}
                    </button>
                  );
                })}
              </div>
            </div>
          )}
        </Card>
      )}

      {/* Multi-domain Acronym Card */}
      {result?.acronymEntry && (
        <Card className="p-5 space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-subtle)] pb-3">
            <div className="flex items-center gap-3">
              <div className="px-3 py-1.5 rounded-xl bg-[var(--primary-soft)] text-[var(--brand-primary)] font-extrabold text-lg tracking-wider">
                {result.acronymEntry.acronym}
              </div>
              <div>
                <h3 className="text-sm font-bold">{t.dictionary.acronymsTitle}</h3>
                <p className="text-xs text-[var(--text-muted)]">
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
                className="p-3.5 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 space-y-1.5"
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
                <p className="text-sm text-[var(--brand-primary)] font-semibold">
                  {m.arTranslation}
                </p>
                {m.descriptionAr && (
                  <p className="text-xs text-[var(--text-muted)] leading-relaxed">
                    {language === 'ar' ? m.descriptionAr : m.descriptionEn ?? m.descriptionAr}
                  </p>
                )}
              </div>
            ))}
          </div>
        </Card>
      )}

      {/* Compound & Partial Suggestions when no exact entry found */}
      {!result?.dictionaryEntry && compoundItems.length > 0 && (
        <Card className="p-4 space-y-3">
          <h4 className="text-xs font-bold text-[var(--text-muted)]">
            {t.dictionary.compoundWords}
          </h4>
          <div className="grid grid-cols-1 md:grid-cols-2 gap-2">
            {compoundItems.map((item) => (
              <button
                key={item.term}
                type="button"
                onClick={() => setQuery(item.term)}
                title={item.enDefinition || item.arTranslation || item.term}
                className="flex items-center justify-between gap-2 px-3 py-2 rounded-xl border border-[var(--border-subtle)] hover:bg-slate-500/10 text-xs text-start transition-colors"
              >
                <span dir="auto" className="font-semibold shrink-0">
                  {item.term}
                </span>
                {item.arTranslation && (
                  <span dir="auto" className="text-[var(--text-muted)] truncate">
                    {item.arTranslation}
                  </span>
                )}
              </button>
            ))}
          </div>
        </Card>
      )}

      {!result?.dictionaryEntry &&
        (partialItems.length > 0 || (result?.suggestions && result.suggestions.length > 0)) && (
          <Card className="p-4 space-y-3">
            <h4 className="text-xs font-bold text-[var(--text-muted)]">
              {t.dictionary.partialMatches}
            </h4>
            <div className="flex flex-wrap gap-2">
              {(partialItems.length > 0
                ? partialItems.map((pm) => ({
                    term: pm.term,
                    preview: pm.arTranslation,
                    pos: pm.pos,
                  }))
                : (result?.suggestions ?? []).map((sug) => ({
                    term: sug.term,
                    preview: sug.previewAr,
                    pos: undefined,
                  }))
              ).map((chip) => (
                <button
                  key={chip.term}
                  type="button"
                  onClick={() => setQuery(chip.term)}
                  title={[chip.term, chip.preview].filter(Boolean).join(' • ')}
                  className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full border border-[var(--border-subtle)] bg-slate-500/5 hover:bg-[var(--primary-soft)] hover:border-[var(--brand-primary)]/40 hover:text-[var(--brand-primary)] text-xs font-semibold transition-colors max-w-full"
                >
                  <span dir="auto" className="truncate">
                    {chip.term}
                  </span>
                  {chip.pos && (
                    <span className="text-[10px] font-mono text-[var(--text-muted)]">
                      [{chip.pos}]
                    </span>
                  )}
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
