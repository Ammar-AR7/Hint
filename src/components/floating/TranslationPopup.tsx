import React, { useEffect, useState } from 'react';
import {
  Copy,
  Maximize2,
  Sparkles,
  Star,
  Volume2,
  X,
} from 'lucide-react';
import { Badge, Button, cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import { listen } from '@tauri-apps/api/event';
import {
  closeFloatingWindow,
  isTauriRuntime,
  openMainWindowWithText,
  searchDictionary,
  speakText,
  translateText,
  useTtsCapabilities,
} from '@/hooks/useHintIpc';
import type { AcronymEntry, DictionarySense } from '@/types';

type PopupMode = 'capturing' | 'translating' | 'ready' | 'no_selection';

declare global {
  interface Window {
    __hintTranslate?: (text: string) => void;
    __hintTranslateNoSelection?: () => void;
  }
}

function getInflectionMeta(
  raw: string,
  lang: 'ar' | 'en'
): { label: string; value: string } {
  const colonIdx = raw.indexOf(':');
  if (colonIdx > 0) {
    const key = raw.slice(0, colonIdx).trim().toLowerCase();
    const value = raw.slice(colonIdx + 1).trim();
    const map: Record<string, { ar: string; en: string }> = {
      v2: { ar: 'الماضي (V2)', en: 'V2' },
      v3: { ar: 'الثالث (V3)', en: 'V3' },
      ing: { ar: '-ing', en: '-ing' },
      s3: { ar: 'المضارع (3rd)', en: '3rd' },
      pl: { ar: 'الجمع', en: 'pl' },
      comp: { ar: 'المقارنة', en: 'comp' },
      sup: { ar: 'التفضيل', en: 'sup' },
    };
    return { label: map[key]?.[lang] ?? key.toUpperCase(), value };
  }
  return { label: '', value: raw };
}

function getPosLabel(pos: string, lang: 'ar' | 'en'): string {
  const map: Record<string, { ar: string; en: string }> = {
    v: { ar: 'فعل', en: 'v' },
    n: { ar: 'اسم', en: 'n' },
    adj: { ar: 'صفة', en: 'adj' },
    adv: { ar: 'ظرف', en: 'adv' },
    phrase: { ar: 'عبارة', en: 'phrase' },
    prep: { ar: 'حرف جر', en: 'prep' },
    conj: { ar: 'ربط', en: 'conj' },
    pron: { ar: 'ضمير', en: 'pron' },
    interj: { ar: 'تعجب', en: 'interj' },
  };
  return map[pos.toLowerCase()]?.[lang] ?? pos;
}

export const TranslationPopup: React.FC = () => {
  const { language, pushToast } = useAppStore();
  const t = getTranslations(language);
  const ttsCaps = useTtsCapabilities();

  const [query, setQuery] = useState('');
  const [translation, setTranslation] = useState('');
  const [phonetic, setPhonetic] = useState('');
  const [badgeLabel, setBadgeLabel] = useState('');
  const [inflections, setInflections] = useState<string[]>([]);
  const [senses, setSenses] = useState<DictionarySense[]>([]);
  const [acronym, setAcronym] = useState<AcronymEntry | null>(null);
  const [mode, setMode] = useState<PopupMode>('capturing');
  const [isFav, setIsFav] = useState(false);

  const resetResults = () => {
    setTranslation('');
    setPhonetic('');
    setBadgeLabel('');
    setInflections([]);
    setSenses([]);
    setAcronym(null);
    setIsFav(false);
  };

  const showNoSelection = () => {
    setQuery('');
    resetResults();
    setMode('no_selection');
  };

  const runLookup = async (text: string) => {
    const clean = text.trim();
    if (!clean) {
      showNoSelection();
      return;
    }
    setQuery(clean);
    resetResults();
    setMode('translating');

    const isArabic = /[\u0600-\u06FF]/.test(clean);
    const wordCount = clean.split(/\s+/).length;
    const dict = wordCount <= 4 ? await searchDictionary(clean, 'all') : null;

    if (dict?.acronymEntry && dict.acronymEntry.meanings.length > 0) {
      const acr = dict.acronymEntry;
      setAcronym(acr);
      setTranslation(
        acr.meanings
          .map((m) => `${m.arTranslation} (${m.fullForm})`)
          .join('\n')
      );
      setBadgeLabel(
        language === 'ar'
          ? `اختصار (${acr.meanings.length})`
          : `Acronym (${acr.meanings.length})`
      );
      setMode('ready');
      return;
    }

    if (
      dict?.dictionaryEntry &&
      dict.dictionaryEntry.exactSenses.length > 0 &&
      wordCount <= 3
    ) {
      const entry = dict.dictionaryEntry;
      const topSenses = entry.exactSenses.slice(0, 6);
      setSenses(topSenses);
      setInflections(entry.inflections ?? []);
      setPhonetic(entry.phonetic ?? '');
      setTranslation(
        topSenses
          .map((s) => `[${s.pos}] ${s.arTranslation || s.enDefinition}`)
          .join('\n')
      );
      setBadgeLabel(
        language === 'ar'
          ? `${topSenses.length} ${topSenses.length === 1 ? 'معنى' : 'معانٍ'}`
          : `${topSenses.length} senses`
      );
      setMode('ready');
      return;
    }

    const res = await translateText({
      text: clean,
      sourceLang: 'auto',
      targetLang: isArabic ? 'en' : 'ar',
      source: 'popup',
    });
    setTranslation(res.translatedText);
    setBadgeLabel(res.engineUsed);
    setMode('ready');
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
    const q = params.get('q');
    if (q && q.trim()) {
      void runLookup(q);
    }

    // Direct global hooks called by Rust win.eval for zero-race text delivery
    window.__hintTranslate = (text: string) => {
      if (text && text.trim()) {
        void runLookup(text);
      } else {
        showNoSelection();
      }
    };
    window.__hintTranslateNoSelection = () => {
      showNoSelection();
    };

    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    void listen<{ text?: string }>('hint://instant-translate-text', (event) => {
      const text = event.payload?.text ?? '';
      if (text.trim()) {
        void runLookup(text);
      } else {
        showNoSelection();
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
      delete window.__hintTranslate;
      delete window.__hintTranslateNoSelection;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleCopy = async () => {
    if (!translation) return;
    try {
      await navigator.clipboard.writeText(translation);
      pushToast(t.common.copied, 'success');
    } catch {
      // ignore
    }
  };

  const handleClose = async () => {
    try {
      await closeFloatingWindow('translation-popup');
    } catch {
      // fallback
    }
    if (isTauriRuntime()) {
      try {
        const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
        await getCurrentWebviewWindow().hide();
      } catch {
        // ignore
      }
    }
  };

  const handleExpand = async () => {
    await openMainWindowWithText(query);
    await handleClose();
  };

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        void handleClose();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const statusText =
    mode === 'capturing'
      ? t.floating.capturing
      : mode === 'translating'
        ? t.translator.translating
        : mode === 'no_selection'
          ? t.floating.noSelection
          : '';

  return (
    <div
      dir={language === 'ar' ? 'rtl' : 'ltr'}
      style={{ background: 'transparent' }}
      className="w-screen h-screen p-2 flex items-start justify-center bg-transparent overflow-hidden"
    >
      <div className="w-full max-w-[424px] max-h-[324px] flex flex-col rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-md p-3.5 gap-2 text-[var(--text-primary)]">
        {/* Draggable Header */}
        <div
          data-tauri-drag-region
          className="flex items-center justify-between gap-2 cursor-move select-none shrink-0"
        >
          <div data-tauri-drag-region className="flex items-center gap-1.5">
            <Sparkles className="w-3.5 h-3.5 text-[var(--brand-primary)]" />
            <span className="text-[11px] font-bold text-[var(--text-muted)]">
              {t.floating.popupTitle}
            </span>
          </div>
          <div className="flex items-center gap-0.5">
            <button
              type="button"
              onMouseDown={(e) => e.stopPropagation()}
              onClick={() => void handleExpand()}
              title={t.floating.expandMain}
              className="p-1 rounded-lg hover:bg-slate-500/10 text-[var(--text-muted)] cursor-pointer"
            >
              <Maximize2 className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onMouseDown={(e) => e.stopPropagation()}
              onClick={() => void handleClose()}
              title={t.common.close}
              className="p-1 rounded-lg hover:bg-slate-500/10 text-[var(--text-muted)] cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        {/* Headword + Phonetic + Badge */}
        {query && (
          <div className="flex flex-wrap items-center gap-1.5 shrink-0">
            <span dir="auto" className="text-base font-extrabold select-text">
              {query}
            </span>
            {phonetic && (
              <span dir="ltr" className="text-[11px] font-mono text-[var(--text-muted)] select-text">
                {phonetic}
              </span>
            )}
            {badgeLabel && <Badge variant="primary">{badgeLabel}</Badge>}
          </div>
        )}

        {/* Labeled Inflections (V2 / V3 / -ing / pl / comp / sup) */}
        {mode === 'ready' && inflections.length > 0 && (
          <div className="flex flex-wrap items-center gap-1 shrink-0">
            {inflections.slice(0, 6).map((raw, idx) => {
              const meta = getInflectionMeta(raw, language);
              return (
                <span
                  key={`${raw}-${idx}`}
                  dir="auto"
                  className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-md border border-[var(--border-subtle)] bg-slate-500/5 text-[10px] select-text"
                >
                  {meta.label && (
                    <span className="text-[var(--text-muted)] font-semibold">{meta.label}:</span>
                  )}
                  <span dir="ltr" className="font-mono font-bold text-[var(--text-primary)]">
                    {meta.value}
                  </span>
                </span>
              );
            })}
          </div>
        )}

        {/* Scrollable VerbAce-style body */}
        <div className="flex-1 min-h-0 overflow-y-auto pe-1 space-y-1.5">
          {mode === 'ready' ? (
            acronym && acronym.meanings.length > 0 ? (
              <div className="space-y-1.5">
                {acronym.meanings.slice(0, 5).map((m, idx) => (
                  <div
                    key={`${m.domain}-${idx}`}
                    className="rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 px-2.5 py-1.5 space-y-0.5 select-text"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <Badge variant="neutral">
                        {language === 'ar' ? m.domainAr : m.domain}
                      </Badge>
                      <span dir="ltr" className="text-[11px] font-mono text-[var(--text-muted)]">
                        {m.fullForm}
                      </span>
                    </div>
                    <p dir="auto" className="text-xs font-bold leading-snug">
                      {m.arTranslation}
                    </p>
                  </div>
                ))}
              </div>
            ) : senses.length > 0 ? (
              <div className="space-y-1.5">
                {senses.map((s, idx) => (
                  <div
                    key={`${s.pos}-${idx}`}
                    className="rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 px-2.5 py-1.5 space-y-0.5 select-text"
                  >
                    <div className="flex items-start gap-2">
                      <Badge variant="primary" className="shrink-0 text-[10px] mt-0.5">
                        {getPosLabel(s.pos, language)}
                      </Badge>
                      <p dir="auto" className="text-xs font-bold leading-snug flex-1">
                        {s.arTranslation || s.enDefinition}
                      </p>
                    </div>
                    {s.arTranslation && s.enDefinition && (
                      <p dir="ltr" className="text-[10px] text-[var(--text-muted)] leading-snug line-clamp-2">
                        {s.enDefinition}
                      </p>
                    )}
                  </div>
                ))}
              </div>
            ) : (
              <p dir="auto" className="text-sm leading-relaxed select-text whitespace-pre-line">
                {translation}
              </p>
            )
          ) : (
            <p
              dir="auto"
              className={cn(
                'text-xs leading-relaxed py-1',
                mode === 'no_selection'
                  ? 'text-[var(--brand-accent)] font-semibold'
                  : 'text-[var(--text-muted)]'
              )}
            >
              {statusText}
            </p>
          )}
        </div>

        {/* Footer Actions */}
        <div className="flex items-center justify-end gap-1 pt-1.5 border-t border-[var(--border-subtle)] shrink-0">
          {(() => {
            const isAr = /[\u0600-\u06FF]/.test(query);
            if (!query || (isAr ? !ttsCaps.hasArabic : !ttsCaps.hasEnglish)) return null;
            return (
              <Button
                size="sm"
                variant="ghost"
                onClick={() => void speakText(query, isAr ? 'ar' : 'en')}
                title={t.common.speak}
              >
                <Volume2 className="w-3.5 h-3.5" />
              </Button>
            );
          })()}
          <Button
            size="sm"
            variant="ghost"
            disabled={!translation}
            onClick={handleCopy}
            title={t.common.copy}
          >
            <Copy className="w-3.5 h-3.5" />
          </Button>
          <Button
            size="sm"
            variant="ghost"
            disabled={mode !== 'ready'}
            onClick={() => setIsFav(!isFav)}
            title={isFav ? t.common.unfavorite : t.common.favorite}
          >
            <Star
              className={cn(
                'w-3.5 h-3.5',
                isFav && 'fill-[var(--brand-accent)] text-[var(--brand-accent)]'
              )}
            />
          </Button>
        </div>
      </div>
    </div>
  );
};
