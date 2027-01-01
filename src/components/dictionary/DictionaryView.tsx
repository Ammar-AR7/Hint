import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  BookOpen,
  ChevronDown,
  ChevronUp,
  Clock,
  Copy,
  Layers,
  Search,
  Star,
  Trash2,
  Volume2,
  X,
} from 'lucide-react';
import { Badge, Button, Card, EmptyState, Input, cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import { searchDictionary, speakText, useTtsCapabilities } from '@/hooks/useHintIpc';
import type {
  DictionaryFilter,
  DictionaryMatchItem,
  DictionarySearchResponse,
  DictionarySense,
  RecentLookupItem,
} from '@/types';

const QUICK_SAMPLES = ['run', 'go', 'pay', 'idle', 'book', 'write', 'AI', 'OS', 'PR', 'API', 'MRI'];
const RECENT_STORAGE_KEY = 'hint-dict-recent-v1';
const MAX_RECENT = 20;
const INITIAL_COMPOUNDS = 8;
const INITIAL_SENSES_PER_POS = 3;

function stripPlaceholderDefinition(def?: string): string {
  if (!def) return '';
  const trimmed = def.trim();
  if (/^FreeDict\s+(Arabic[–-]English|English[–-]Arabic)\s+Lexicon/i.test(trimmed)) {
    return '';
  }
  return trimmed;
}

function loadRecentLookups(): RecentLookupItem[] {
  try {
    const raw = localStorage.getItem(RECENT_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter((x) => x && typeof x.term === 'string' && x.term.trim().length > 0)
      .slice(0, MAX_RECENT);
  } catch {
    return [];
  }
}

function saveRecentLookups(items: RecentLookupItem[]) {
  try {
    localStorage.setItem(RECENT_STORAGE_KEY, JSON.stringify(items.slice(0, MAX_RECENT)));
  } catch {
    // ignore storage errors
  }
}

function splitDefAndExample(rawDef: string): { def: string; example: string } {
  const clean = stripPlaceholderDefinition(rawDef);
  if (!clean) return { def: '', example: '' };
  const idx = clean.indexOf(' — e.g. ');
  if (idx === -1) return { def: clean, example: '' };
  const def = clean.slice(0, idx).trim();
  const example = clean
    .slice(idx + ' — e.g. '.length)
    .trim()
    .replace(/^["“]|["”]$/g, '');
  return { def, example };
}

function getInflectionMeta(
  raw: string,
  lang: 'ar' | 'en'
): { label: string; value: string } {
  const colonIdx = raw.indexOf(':');
  if (colonIdx > 0) {
    const key = raw.slice(0, colonIdx).trim().toLowerCase();
    const value = raw.slice(colonIdx + 1).trim();
    const labelMap: Record<string, { ar: string; en: string }> = {
      v2: { ar: 'الماضي (V2)', en: 'Past (V2)' },
      v3: { ar: 'التصريف الثالث (V3)', en: 'Past Part. (V3)' },
      ing: { ar: 'المستمر (-ing)', en: 'Pres. Part.' },
      s3: { ar: 'المضارع (3rd)', en: '3rd Person' },
      pl: { ar: 'الجمع', en: 'Plural' },
      comp: { ar: 'المقارنة', en: 'Comparative' },
      sup: { ar: 'التفضيل', en: 'Superlative' },
    };
    const meta = labelMap[key];
    return {
      label: meta ? meta[lang] : key.toUpperCase(),
      value,
    };
  }
  return { label: '', value: raw };
}

function getPosLabel(pos: string, lang: 'ar' | 'en'): string {
  const map: Record<string, { ar: string; en: string }> = {
    v: { ar: 'فعل (v)', en: 'Verb' },
    n: { ar: 'اسم (n)', en: 'Noun' },
    adj: { ar: 'صفة (adj)', en: 'Adjective' },
    adv: { ar: 'ظرف (adv)', en: 'Adverb' },
    conj: { ar: 'أداة ربط', en: 'Conj.' },
    prep: { ar: 'حرف جر', en: 'Prep.' },
    det: { ar: 'أداة تعريف', en: 'Det.' },
    pron: { ar: 'ضمير', en: 'Pron.' },
    aux: { ar: 'فعل مساعد', en: 'Aux.' },
    interj: { ar: 'تعجب / تحية', en: 'Interj.' },
    phrase: { ar: 'عبارة', en: 'Phrase' },
    dict: { ar: 'ترجمة', en: 'Translation' },
    ترجمة: { ar: 'ترجمة', en: 'Translation' },
    مرادفات: { ar: 'مرادفات', en: 'Synonyms' },
  };
  return map[pos]?.[lang] ?? pos;
}

function getPosBadgeClass(pos: string): string {
  switch (pos) {
    case 'v':
      return 'bg-sky-500/12 text-sky-700 dark:text-sky-300 border-sky-500/25';
    case 'n':
      return 'bg-emerald-500/12 text-emerald-700 dark:text-emerald-300 border-emerald-500/25';
    case 'adj':
      return 'bg-amber-500/14 text-amber-800 dark:text-amber-300 border-amber-500/30';
    case 'adv':
      return 'bg-violet-500/12 text-violet-700 dark:text-violet-300 border-violet-500/25';
    default:
      return 'bg-[var(--primary-soft)] text-[var(--brand-primary)] border-[var(--brand-primary)]/25';
  }
}

export const DictionaryView: React.FC = () => {
  const { language, pendingDictionaryQuery, setPendingDictionaryQuery, pushToast } =
    useAppStore();
  const t = getTranslations(language);
  const ttsCaps = useTtsCapabilities();

  const [query, setQuery] = useState('');
  const [filter, setFilter] = useState<DictionaryFilter>('all');
  const [result, setResult] = useState<DictionarySearchResponse | null>(null);
  const [favSet, setFavSet] = useState<Record<string, boolean>>({});
  const [recent, setRecent] = useState<RecentLookupItem[]>(() => loadRecentLookups());
  const [dropdownOpen, setDropdownOpen] = useState(false);
  const [dropdownIdx, setDropdownIdx] = useState(-1);
  const [activePosTab, setActivePosTab] = useState<string>('all');
  const [showAllCompounds, setShowAllCompounds] = useState(false);
  const [expandedPos, setExpandedPos] = useState<Record<string, boolean>>({});

  const searchWrapRef = useRef<HTMLDivElement>(null);

  const recordRecent = (termRaw: string, previewRaw: string) => {
    const clean = termRaw.trim();
    if (!clean || clean.length > 60) return;
    const isAr = /[\u0600-\u06FF]/.test(clean);
    const shortPreview = (previewRaw || '')
      .replace(/^FreeDict.*$/i, '')
      .trim()
      .split(/[،,;]/)[0]
      ?.trim()
      .slice(0, 42) || '';

    setRecent((prev) => {
      const next: RecentLookupItem[] = [
        {
          term: clean,
          preview: shortPreview,
          lang: isAr ? ('ar' as const) : ('en' as const),
          ts: Date.now(),
        },
        ...prev.filter((r) => r.term.toLowerCase() !== clean.toLowerCase()),
      ].slice(0, MAX_RECENT);
      saveRecentLookups(next);
      return next;
    });
  };

  const removeRecent = (term: string) => {
    setRecent((prev) => {
      const next = prev.filter((r) => r.term.toLowerCase() !== term.toLowerCase());
      saveRecentLookups(next);
      return next;
    });
  };

  const clearRecent = () => {
    setRecent([]);
    saveRecentLookups([]);
  };

  const handleCopy = async (text: string) => {
    const clean = text.trim();
    if (!clean) return;
    try {
      await navigator.clipboard.writeText(clean);
      pushToast(t.common.copied, 'success');
    } catch {
      pushToast(clean.slice(0, 24), 'info');
    }
  };

  useEffect(() => {
    if (pendingDictionaryQuery) {
      setQuery(pendingDictionaryQuery);
      setPendingDictionaryQuery('');
    }
  }, [pendingDictionaryQuery, setPendingDictionaryQuery]);

  // Close predictive dropdown on outside click
  useEffect(() => {
    const onPointerDown = (e: MouseEvent) => {
      if (searchWrapRef.current && !searchWrapRef.current.contains(e.target as Node)) {
        setDropdownOpen(false);
      }
    };
    document.addEventListener('mousedown', onPointerDown);
    return () => document.removeEventListener('mousedown', onPointerDown);
  }, []);

  // Fast live search
  useEffect(() => {
    let active = true;
    setActivePosTab('all');
    setShowAllCompounds(false);
    setExpandedPos({});
    setDropdownIdx(-1);

    if (!query.trim()) {
      setResult(null);
      return;
    }

    const timer = setTimeout(async () => {
      const res = await searchDictionary(query, filter);
      if (active) setResult(res);
    }, 75);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [query, filter]);

  // Record lookup automatically once user settles on a valid result (~900ms)
  useEffect(() => {
    const clean = query.trim();
    if (!clean || !result || result.query.trim().toLowerCase() !== clean.toLowerCase()) return;
    const preview =
      result.dictionaryEntry?.exactSenses.find((s) => s.arTranslation?.trim())?.arTranslation ||
      result.acronymEntry?.meanings[0]?.arTranslation ||
      '';
    if (!preview && !result.dictionaryEntry && !result.acronymEntry) return;
    const tmr = setTimeout(() => {
      recordRecent(result.dictionaryEntry?.word || result.acronymEntry?.acronym || clean, preview);
    }, 900);
    return () => clearTimeout(tmr);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [result]);

  const selectTerm = (term: string, preview = '') => {
    setQuery(term);
    setDropdownOpen(false);
    setDropdownIdx(-1);
    recordRecent(term, preview);
  };

  const toggleFav = (key: string) => {
    setFavSet((prev) => {
      const next = !prev[key];
      pushToast(next ? t.common.favorite : t.common.unfavorite, 'success');
      return { ...prev, [key]: next };
    });
  };

  // Group exact senses cleanly by POS (Cambridge/Oxford/VerbAce)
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

  // Primary summary translation strip right under headword + inflections
  const primaryTranslationSummary = useMemo(() => {
    if (!result?.dictionaryEntry) return '';
    const collected: string[] = [];
    const seen = new Set<string>();
    for (const s of result.dictionaryEntry.exactSenses) {
      const raw = s.arTranslation?.trim();
      if (!raw) continue;
      for (const piece of raw.split(/[،,;]+/)) {
        const clean = piece.trim();
        const k = clean.toLowerCase();
        if (clean && !seen.has(k) && collected.length < 10) {
          seen.add(k);
          collected.push(clean);
        }
      }
    }
    const isArQuery = /[\u0600-\u06FF]/.test(result.dictionaryEntry.word);
    return collected.join(isArQuery ? ', ' : '، ');
  }, [result?.dictionaryEntry]);

  // Labeled grammatical inflections directly under headword + IPA
  const parsedInflections = useMemo(() => {
    const rawList = result?.dictionaryEntry?.inflections ?? [];
    const seen = new Set<string>();
    const out: Array<{ label: string; value: string; raw: string }> = [];
    for (const raw of rawList) {
      const item = getInflectionMeta(raw, language);
      const key = `${item.label}:${item.value.toLowerCase()}`;
      if (item.value && !seen.has(key)) {
        seen.add(key);
        out.push({ ...item, raw });
      }
    }
    return out;
  }, [result?.dictionaryEntry?.inflections, language]);

  // Compound words / phrasal verbs (deduped)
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

  // Partial matches (deduped)
  const partialItems = useMemo<DictionaryMatchItem[]>(() => {
    if (result?.partialMatches && result.partialMatches.length > 0) {
      return result.partialMatches;
    }
    return result?.dictionaryEntry?.partialMatches ?? [];
  }, [result?.partialMatches, result?.dictionaryEntry?.partialMatches]);

  // Predictive dropdown suggestions: matching recent items first, then instant dict/compound hits
  const dropdownSuggestions = useMemo(() => {
    const q = query.trim().toLowerCase();
    const out: Array<{ term: string; preview: string; source: 'recent' | 'dict' | 'compound' }> = [];
    const seen = new Set<string>();

    for (const r of recent) {
      if (!q || r.term.toLowerCase().includes(q) || r.preview.toLowerCase().includes(q)) {
        const k = r.term.toLowerCase();
        if (seen.add(k)) {
          out.push({ term: r.term, preview: r.preview, source: 'recent' });
        }
      }
      if (out.length >= (q ? 4 : 8)) break;
    }

    if (q && result) {
      if (result.dictionaryEntry) {
        const k = result.dictionaryEntry.word.toLowerCase();
        if (seen.add(k)) {
          out.push({
            term: result.dictionaryEntry.word,
            preview: primaryTranslationSummary.split(/[،,]/)[0]?.trim() || '',
            source: 'dict',
          });
        }
      }
      for (const pm of partialItems) {
        if (out.length >= 9) break;
        const k = pm.term.toLowerCase();
        if (seen.add(k)) {
          out.push({
            term: pm.term,
            preview: pm.arTranslation?.split(/[،,;]/)[0]?.trim() || '',
            source: 'dict',
          });
        }
      }
      for (const cm of compoundItems) {
        if (out.length >= 10) break;
        const k = cm.term.toLowerCase();
        if (seen.add(k)) {
          out.push({
            term: cm.term,
            preview: cm.arTranslation?.split(/[،,;]/)[0]?.trim() || '',
            source: 'compound',
          });
        }
      }
    }
    return out;
  }, [query, recent, result, partialItems, compoundItems, primaryTranslationSummary]);

  const visiblePosGroups = useMemo(() => {
    if (activePosTab === 'all') return groupedSenses;
    return groupedSenses.filter(([pos]) => pos === activePosTab);
  }, [groupedSenses, activePosTab]);

  const visibleCompounds = showAllCompounds
    ? compoundItems
    : compoundItems.slice(0, INITIAL_COMPOUNDS);

  const hasAnyResult = Boolean(
    result?.dictionaryEntry ||
      result?.acronymEntry ||
      compoundItems.length > 0 ||
      partialItems.length > 0 ||
      (result?.suggestions && result.suggestions.length > 0)
  );

  const handleSearchKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (!dropdownOpen || dropdownSuggestions.length === 0) {
      if (e.key === 'Enter' && query.trim()) {
        recordRecent(query.trim(), primaryTranslationSummary);
        setDropdownOpen(false);
      }
      return;
    }
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setDropdownIdx((i) => (i + 1) % dropdownSuggestions.length);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setDropdownIdx((i) => (i <= 0 ? dropdownSuggestions.length - 1 : i - 1));
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const chosen = dropdownSuggestions[dropdownIdx];
      if (chosen) {
        selectTerm(chosen.term, chosen.preview);
      } else if (query.trim()) {
        recordRecent(query.trim(), primaryTranslationSummary);
        setDropdownOpen(false);
      }
    } else if (e.key === 'Escape') {
      setDropdownOpen(false);
    }
  };

  return (
    <div className="space-y-4">
      <div>
        <h2 className="text-xl font-extrabold">{t.dictionary.title}</h2>
        <p className="text-xs text-[var(--text-muted)] mt-0.5">
          {t.dictionary.subtitle}
        </p>
      </div>

      {/* Search Bar + Predictive Recent Dropdown + Filter */}
      <Card className="p-4 space-y-3 overflow-visible">
        <div className="flex flex-col sm:flex-row gap-3">
          <div ref={searchWrapRef} className="relative flex-1">
            <Search className="w-4 h-4 text-[var(--text-muted)] absolute top-3 start-3.5 pointer-events-none" />
            <Input
              value={query}
              onFocus={() => setDropdownOpen(true)}
              onChange={(e) => {
                setQuery(e.target.value);
                setDropdownOpen(true);
              }}
              onKeyDown={handleSearchKeyDown}
              placeholder={t.dictionary.searchPlaceholder}
              className="ps-10 pe-9"
            />
            {query && (
              <button
                type="button"
                onClick={() => {
                  setQuery('');
                  setResult(null);
                  setDropdownOpen(true);
                }}
                aria-label={t.common.clear}
                className="absolute top-2.5 end-2.5 p-1 rounded-lg text-[var(--text-muted)] hover:text-[var(--text-primary)] hover:bg-slate-500/10"
              >
                <X className="w-3.5 h-3.5" />
              </button>
            )}

            {/* Predictive Dropdown (Recent Lookups + Inline Translations) */}
            {dropdownOpen && dropdownSuggestions.length > 0 && (
              <div className="absolute top-full mt-1.5 start-0 end-0 z-40 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xl p-1.5 max-h-72 overflow-y-auto">
                {dropdownSuggestions.map((sug, idx) => (
                  <button
                    key={`${sug.source}-${sug.term}`}
                    type="button"
                    onMouseDown={(e) => {
                      e.preventDefault();
                      selectTerm(sug.term, sug.preview);
                    }}
                    className={cn(
                      'w-full flex items-center justify-between gap-3 px-3 py-2 rounded-xl text-xs text-start transition-colors',
                      idx === dropdownIdx
                        ? 'bg-[var(--primary-soft)] text-[var(--brand-primary)]'
                        : 'hover:bg-slate-500/10'
                    )}
                  >
                    <div className="flex items-center gap-2 min-w-0">
                      {sug.source === 'recent' ? (
                        <Clock className="w-3.5 h-3.5 text-[var(--text-muted)] shrink-0" />
                      ) : (
                        <Search className="w-3.5 h-3.5 text-[var(--brand-primary)] shrink-0" />
                      )}
                      <span dir="auto" className="font-bold truncate">
                        {sug.term}
                      </span>
                    </div>
                    {sug.preview && (
                      <span
                        dir="auto"
                        className="text-[11px] text-[var(--text-muted)] truncate max-w-[48%]"
                      >
                        {sug.preview}
                      </span>
                    )}
                  </button>
                ))}
              </div>
            )}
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
                    ? 'bg-[var(--brand-primary)] text-[var(--color-primary-foreground)] shadow-sm'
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
              onClick={() => selectTerm(sample)}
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

      {/* Last 20 Recent Lookups (when search input is empty) */}
      {!query.trim() && recent.length > 0 && (
        <Card className="p-4 space-y-3">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Clock className="w-4 h-4 text-[var(--brand-primary)]" />
              <h3 className="text-xs font-bold text-[var(--text-primary)]">
                {language === 'ar'
                  ? `آخر ${recent.length} كلمة بحثت عنها`
                  : `Recent Lookups (${recent.length})`}
              </h3>
            </div>
            <button
              type="button"
              onClick={clearRecent}
              className="inline-flex items-center gap-1 text-[11px] font-semibold text-[var(--text-muted)] hover:text-rose-500 transition-colors"
            >
              <Trash2 className="w-3 h-3" />
              {language === 'ar' ? 'مسح الكل' : 'Clear all'}
            </button>
          </div>
          <div className="flex flex-wrap gap-2">
            {recent.map((item) => (
              <div
                key={item.term}
                className="group inline-flex items-center gap-1.5 px-2.5 py-1.5 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 hover:border-[var(--brand-primary)]/40 hover:bg-[var(--primary-soft)] transition-colors"
              >
                <button
                  type="button"
                  onClick={() => selectTerm(item.term, item.preview)}
                  className="flex flex-col items-start text-start leading-tight"
                >
                  <span dir="auto" className="text-xs font-bold text-[var(--text-primary)]">
                    {item.term}
                  </span>
                  {item.preview && (
                    <span
                      dir="auto"
                      className="text-[10px] text-[var(--text-muted)] truncate max-w-[140px]"
                    >
                      {item.preview}
                    </span>
                  )}
                </button>
                <button
                  type="button"
                  onClick={() => removeRecent(item.term)}
                  aria-label={t.common.delete}
                  className="p-0.5 rounded text-[var(--text-muted)]/60 hover:text-rose-500 opacity-70 group-hover:opacity-100"
                >
                  <X className="w-3 h-3" />
                </button>
              </div>
            ))}
          </div>
        </Card>
      )}

      {/* World-Class Scannable Bilingual Dictionary Card */}
      {result?.dictionaryEntry && (
        <Card className="p-5 space-y-4">
          {/* 1. Header Zone: Headword + IPA + Audio + Favorite */}
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div className="space-y-2 min-w-0">
              <div className="flex items-center gap-3 flex-wrap">
                <h3
                  dir="auto"
                  className="text-[28px] leading-tight font-extrabold tracking-tight select-text"
                >
                  {result.dictionaryEntry.word}
                </h3>
                {result.dictionaryEntry.phonetic && (
                  <span
                    dir="ltr"
                    className="text-sm font-mono px-2.5 py-0.5 rounded-lg bg-slate-500/10 text-[var(--text-muted)] border border-[var(--border-subtle)]"
                  >
                    {result.dictionaryEntry.phonetic}
                  </span>
                )}
              </div>

              {/* 2. Labeled Inflections directly beneath headword & IPA */}
              {parsedInflections.length > 0 && (
                <div className="flex flex-wrap items-center gap-1.5">
                  <span className="text-[11px] font-semibold text-[var(--text-muted)] me-1">
                    {t.dictionary.inflections}:
                  </span>
                  {parsedInflections.map((inf) => (
                    <span
                      key={`${inf.label}-${inf.value}`}
                      className="inline-flex items-center gap-1 px-2 py-0.5 rounded-lg border border-[var(--border-subtle)] bg-slate-500/5 text-[11px]"
                    >
                      {inf.label && (
                        <span className="text-[var(--text-muted)] font-medium">
                          {inf.label}:
                        </span>
                      )}
                      <span dir="ltr" className="font-mono font-semibold text-[var(--text-primary)]">
                        {inf.value}
                      </span>
                    </span>
                  ))}
                </div>
              )}
            </div>

            <div className="flex items-center gap-1.5 shrink-0">
              {(() => {
                const isAr = /[\u0600-\u06FF]/.test(result.dictionaryEntry!.word);
                const canSpeak = isAr ? ttsCaps.hasArabic : ttsCaps.hasEnglish;
                if (!canSpeak) return null;
                return (
                  <Button
                    size="sm"
                    variant="outline"
                    onClick={() => void speakText(result.dictionaryEntry!.word, isAr ? 'ar' : 'en')}
                  >
                    <Volume2 className="w-3.5 h-3.5" />
                    {t.common.speak}
                  </Button>
                );
              })()}
              <Button
                size="sm"
                variant="outline"
                onClick={() =>
                  void handleCopy(primaryTranslationSummary || result.dictionaryEntry!.word)
                }
                title={t.common.copy}
              >
                <Copy className="w-3.5 h-3.5" />
                {t.common.copy}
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

          {/* 3. Primary Arabic Translation Summary Strip (answer in < 1 second) */}
          {primaryTranslationSummary && (
            <div className="px-4 py-2.5 rounded-xl bg-[var(--primary-soft)] border border-[var(--brand-primary)]/20 flex items-center justify-between gap-3">
              <p
                dir={/[\u0600-\u06FF]/.test(result.dictionaryEntry.word) ? 'ltr' : 'rtl'}
                className="text-base font-bold text-[var(--brand-primary)] leading-relaxed select-text flex-1 min-w-0"
              >
                {primaryTranslationSummary}
              </p>
              <button
                type="button"
                onClick={() => void handleCopy(primaryTranslationSummary)}
                title={t.common.copy}
                aria-label={t.common.copy}
                className="p-1.5 rounded-lg text-[var(--brand-primary)]/80 hover:text-[var(--brand-primary)] hover:bg-[var(--brand-primary)]/10 transition-colors shrink-0"
              >
                <Copy className="w-4 h-4" />
              </button>
            </div>
          )}

          {/* 4. Horizontal POS Tabs (eliminate scroll fatigue) */}
          {groupedSenses.length > 1 && (
            <div className="flex flex-wrap items-center gap-1.5 border-b border-[var(--border-subtle)] pb-2.5">
              <button
                type="button"
                onClick={() => setActivePosTab('all')}
                className={cn(
                  'px-3 py-1 rounded-full text-xs font-semibold border transition-colors',
                  activePosTab === 'all'
                    ? 'bg-[var(--brand-primary)] text-[var(--color-primary-foreground)] border-transparent'
                    : 'border-[var(--border-subtle)] text-[var(--text-muted)] hover:bg-slate-500/10'
                )}
              >
                {t.common.all} ({result.dictionaryEntry.exactSenses.length})
              </button>
              {groupedSenses.map(([pos, senses]) => (
                <button
                  key={pos}
                  type="button"
                  onClick={() => setActivePosTab(pos)}
                  className={cn(
                    'px-3 py-1 rounded-full text-xs font-semibold border transition-colors',
                    activePosTab === pos
                      ? 'bg-[var(--brand-primary)] text-[var(--color-primary-foreground)] border-transparent'
                      : 'border-[var(--border-subtle)] text-[var(--text-muted)] hover:bg-slate-500/10'
                  )}
                >
                  {getPosLabel(pos, language)} ({senses.length})
                </button>
              ))}
            </div>
          )}

          {/* 5. Numbered Scannable Senses (hairline-separated, zero cluttered boxes) */}
          <div className="space-y-4">
            {visiblePosGroups.map(([pos, senses]) => {
              const isExpanded = Boolean(expandedPos[pos]) || activePosTab !== 'all';
              const shown = isExpanded ? senses : senses.slice(0, INITIAL_SENSES_PER_POS);
              const hiddenCount = senses.length - shown.length;
              return (
                <div key={pos} className="space-y-2">
                  <div className="flex items-center gap-2">
                    <span
                      className={cn(
                        'inline-flex items-center px-2 py-0.5 rounded-md border text-[11px] font-bold',
                        getPosBadgeClass(pos)
                      )}
                    >
                      {getPosLabel(pos, language)}
                    </span>
                  </div>

                  <div className="divide-y divide-[var(--border-subtle)]/70 border-s-2 border-[var(--border-subtle)] ps-3.5">
                    {shown.map((sense, idx) => {
                      const { def, example } = splitDefAndExample(sense.enDefinition);
                      const finalEx = sense.exampleEn || example;
                      return (
                        <div key={`${pos}-${idx}`} className="py-2.5 first:pt-1 last:pb-1 space-y-1 group">
                          <div className="flex items-start gap-2">
                            <span className="text-xs font-bold text-[var(--brand-primary)] tabular-nums mt-0.5 shrink-0">
                              {idx + 1}.
                            </span>
                            <div className="flex-1 min-w-0 space-y-1">
                              {sense.arTranslation && (
                                <p
                                  dir="auto"
                                  className="text-sm font-bold text-[var(--text-primary)] leading-snug select-text"
                                >
                                  {sense.arTranslation}
                                </p>
                              )}
                              {def && (
                                <p
                                  dir="ltr"
                                  className="text-xs text-[var(--text-muted)] leading-relaxed select-text"
                                >
                                  {def}
                                </p>
                              )}
                              {finalEx && (
                                <div className="ps-2.5 border-s border-[var(--brand-accent)]/50 space-y-0.5 pt-0.5">
                                  <p
                                    dir="ltr"
                                    className="text-xs italic text-[var(--text-primary)]/80 select-text"
                                  >
                                    “{finalEx}”
                                  </p>
                                  {sense.exampleAr && (
                                    <p
                                      dir="rtl"
                                      className="text-[11px] text-[var(--text-muted)] select-text"
                                    >
                                      {sense.exampleAr}
                                    </p>
                                  )}
                                </div>
                              )}
                            </div>
                            {(sense.arTranslation || def) && (
                              <button
                                type="button"
                                onClick={() => void handleCopy(sense.arTranslation || def)}
                                title={t.common.copy}
                                aria-label={t.common.copy}
                                className="p-1 rounded-md text-[var(--text-muted)] hover:text-[var(--brand-primary)] hover:bg-slate-500/10 opacity-60 group-hover:opacity-100 focus:opacity-100 transition-opacity shrink-0"
                              >
                                <Copy className="w-3.5 h-3.5" />
                              </button>
                            )}
                          </div>
                        </div>
                      );
                    })}
                  </div>

                  {hiddenCount > 0 && (
                    <button
                      type="button"
                      onClick={() => setExpandedPos((prev) => ({ ...prev, [pos]: true }))}
                      className="inline-flex items-center gap-1 text-[11px] font-semibold text-[var(--brand-primary)] hover:underline ps-3.5"
                    >
                      <ChevronDown className="w-3.5 h-3.5" />
                      {language === 'ar'
                        ? `عرض ${hiddenCount} معانٍ إضافية`
                        : `Show ${hiddenCount} more meanings`}
                    </button>
                  )}
                </div>
              );
            })}
          </div>

          {/* 6. Compound Words & Phrasal Verbs (Arabic/English translation smoothly underneath) */}
          {compoundItems.length > 0 && (
            <div className="space-y-2.5 pt-3 border-t border-[var(--border-subtle)]">
              <div className="flex items-center justify-between gap-2">
                <h4 className="text-xs font-bold text-[var(--text-muted)]">
                  {t.dictionary.compoundWords} ({compoundItems.length})
                </h4>
                {compoundItems.length > INITIAL_COMPOUNDS && (
                  <button
                    type="button"
                    onClick={() => setShowAllCompounds((v) => !v)}
                    className="inline-flex items-center gap-1 text-[11px] font-semibold text-[var(--brand-primary)] hover:underline"
                  >
                    {showAllCompounds ? (
                      <>
                        <ChevronUp className="w-3.5 h-3.5" />
                        {language === 'ar' ? 'عرض أقل' : 'Show less'}
                      </>
                    ) : (
                      <>
                        <ChevronDown className="w-3.5 h-3.5" />
                        {language === 'ar'
                          ? `عرض الكل (${compoundItems.length})`
                          : `Show all (${compoundItems.length})`}
                      </>
                    )}
                  </button>
                )}
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2">
                {visibleCompounds.map((item) => {
                  const subText = item.arTranslation?.trim() || stripPlaceholderDefinition(item.enDefinition);
                  return (
                    <button
                      key={item.term}
                      type="button"
                      onClick={() => selectTerm(item.term, item.arTranslation)}
                      title={item.enDefinition || item.arTranslation || item.term}
                      className="flex flex-col items-start gap-0.5 px-3 py-2 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 hover:bg-[var(--primary-soft)] hover:border-[var(--brand-primary)]/40 text-start transition-colors"
                    >
                      <div className="flex items-center gap-1.5 w-full min-w-0">
                        <span dir="auto" className="text-xs font-bold text-[var(--text-primary)] truncate">
                          {item.term}
                        </span>
                        {item.pos && (
                          <span className="text-[10px] font-mono text-[var(--text-muted)] shrink-0">
                            [{item.pos}]
                          </span>
                        )}
                      </div>
                      {subText && (
                        <span
                          dir="auto"
                          className={cn(
                            'text-[11px] leading-snug line-clamp-2 w-full',
                            item.arTranslation?.trim()
                              ? 'text-[var(--brand-primary)]'
                              : 'text-[var(--text-muted)]'
                          )}
                        >
                          {subText}
                        </span>
                      )}
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          {/* 7. Partial Matches — Compact wrapped inline chips with translation underneath */}
          {partialItems.length > 0 && (
            <div className="space-y-2.5 pt-3 border-t border-[var(--border-subtle)]">
              <h4 className="text-xs font-bold text-[var(--text-muted)]">
                {t.dictionary.partialMatches}
              </h4>
              <div className="flex flex-wrap gap-2">
                {partialItems.map((pm) => {
                  const sub = pm.arTranslation?.split(/[،,;]/)[0]?.trim() || '';
                  const tooltip = [pm.term, pm.arTranslation, pm.enDefinition]
                    .filter(Boolean)
                    .join(' • ');
                  return (
                    <button
                      key={pm.term}
                      type="button"
                      onClick={() => selectTerm(pm.term, sub)}
                      title={tooltip}
                      className="flex flex-col items-start gap-0.5 px-3 py-1.5 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 hover:bg-[var(--primary-soft)] hover:border-[var(--brand-primary)]/40 transition-colors max-w-[180px]"
                    >
                      <span dir="auto" className="text-xs font-bold text-[var(--text-primary)] truncate w-full text-start">
                        {pm.term}
                      </span>
                      {sub && (
                        <span
                          dir="auto"
                          className="text-[10px] text-[var(--text-muted)] truncate w-full text-start"
                        >
                          {sub}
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
                className="group p-3.5 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 space-y-1.5"
              >
                <div className="flex items-center justify-between gap-2">
                  <Badge variant="success">
                    <Layers className="w-3 h-3" />
                    {language === 'ar' ? m.domainAr : m.domain}
                  </Badge>
                  <button
                    type="button"
                    onClick={() => void handleCopy(`${m.fullForm} — ${m.arTranslation}`)}
                    title={t.common.copy}
                    aria-label={t.common.copy}
                    className="p-1 rounded-md text-[var(--text-muted)] hover:text-[var(--brand-primary)] hover:bg-slate-500/10 opacity-60 group-hover:opacity-100 focus:opacity-100 transition-opacity shrink-0"
                  >
                    <Copy className="w-3.5 h-3.5" />
                  </button>
                </div>
                <p dir="ltr" className="text-sm font-bold select-text">
                  {m.fullForm}
                </p>
                <p className="text-sm text-[var(--brand-primary)] font-semibold select-text">
                  {m.arTranslation}
                </p>
                {m.descriptionAr && (
                  <p className="text-xs text-[var(--text-muted)] leading-relaxed select-text">
                    {language === 'ar' ? m.descriptionAr : m.descriptionEn ?? m.descriptionAr}
                  </p>
                )}
              </div>
            ))}
          </div>
        </Card>
      )}

      {/* Fallback Compounds / Partials when no exact entry found */}
      {!result?.dictionaryEntry && compoundItems.length > 0 && (
        <Card className="p-4 space-y-3">
          <h4 className="text-xs font-bold text-[var(--text-muted)]">
            {t.dictionary.compoundWords}
          </h4>
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2">
            {visibleCompounds.map((item) => (
              <button
                key={item.term}
                type="button"
                onClick={() => selectTerm(item.term, item.arTranslation)}
                className="flex flex-col items-start gap-0.5 px-3 py-2 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 hover:bg-[var(--primary-soft)] text-start transition-colors"
              >
                <span dir="auto" className="text-xs font-bold">
                  {item.term}
                </span>
                {(item.arTranslation || item.enDefinition) && (
                  <span dir="auto" className="text-[11px] text-[var(--brand-primary)] line-clamp-2">
                    {item.arTranslation || item.enDefinition}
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
                    preview: pm.arTranslation?.split(/[،,;]/)[0]?.trim() || '',
                  }))
                : (result?.suggestions ?? []).map((sug) => ({
                    term: sug.term,
                    preview: sug.previewAr?.split(/[،,;]/)[0]?.trim() || '',
                  }))
              ).map((chip) => (
                <button
                  key={chip.term}
                  type="button"
                  onClick={() => selectTerm(chip.term, chip.preview)}
                  className="flex flex-col items-start gap-0.5 px-3 py-1.5 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 hover:bg-[var(--primary-soft)] transition-colors max-w-[180px]"
                >
                  <span dir="auto" className="text-xs font-bold truncate w-full text-start">
                    {chip.term}
                  </span>
                  {chip.preview && (
                    <span dir="auto" className="text-[10px] text-[var(--text-muted)] truncate w-full text-start">
                      {chip.preview}
                    </span>
                  )}
                </button>
              ))}
            </div>
          </Card>
        )}

      {/* Empty state (only when query empty AND no recent lookups yet) */}
      {!query.trim() && recent.length === 0 && (
        <EmptyState
          icon={BookOpen}
          title={t.dictionary.emptyTitle}
          description={t.dictionary.emptyDesc}
        />
      )}

      {query.trim() && !hasAnyResult && result && (
        <EmptyState
          icon={Search}
          title={t.dictionary.noResultsTitle}
          description={t.dictionary.noResultsDesc}
        />
      )}
    </div>
  );
};
