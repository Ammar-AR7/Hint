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
} from '@/hooks/useHintIpc';

type PopupMode = 'capturing' | 'translating' | 'ready' | 'no_selection';

declare global {
  interface Window {
    __hintTranslate?: (text: string) => void;
    __hintTranslateNoSelection?: () => void;
  }
}

export const TranslationPopup: React.FC = () => {
  const { language, pushToast } = useAppStore();
  const t = getTranslations(language);

  const [query, setQuery] = useState('');
  const [translation, setTranslation] = useState('');
  const [phonetic, setPhonetic] = useState('');
  const [badgeLabel, setBadgeLabel] = useState('');
  const [mode, setMode] = useState<PopupMode>('capturing');
  const [isFav, setIsFav] = useState(false);

  const showNoSelection = () => {
    setQuery('');
    setTranslation('');
    setPhonetic('');
    setBadgeLabel('');
    setIsFav(false);
    setMode('no_selection');
  };

  const runLookup = async (text: string) => {
    const clean = text.trim();
    if (!clean) {
      showNoSelection();
      return;
    }
    setQuery(clean);
    setTranslation('');
    setPhonetic('');
    setBadgeLabel('');
    setIsFav(false);
    setMode('translating');

    const isArabic = /[\u0600-\u06FF]/.test(clean);
    const dict = await searchDictionary(clean, 'all');
    if (dict.acronymEntry && dict.acronymEntry.meanings.length > 0) {
      const first = dict.acronymEntry.meanings[0];
      setTranslation(`${first.arTranslation} (${first.fullForm})`);
      setBadgeLabel(language === 'ar' ? first.domainAr : first.domain);
      setPhonetic('');
      setMode('ready');
      return;
    }
    if (
      dict.dictionaryEntry &&
      dict.dictionaryEntry.exactSenses.length > 0 &&
      clean.split(/\s+/).length <= 3
    ) {
      const first = dict.dictionaryEntry.exactSenses[0];
      setTranslation(first.arTranslation);
      setBadgeLabel(`[${first.pos}]`);
      setPhonetic(dict.dictionaryEntry.phonetic ?? '');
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
    setPhonetic('');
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
      <div className="w-full max-w-[380px] rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-md p-3.5 space-y-2.5 text-[var(--text-primary)]">
        {/* Draggable Header */}
        <div
          data-tauri-drag-region
          className="flex items-center justify-between gap-2 cursor-move select-none"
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

        {/* Source word */}
        {query && (
          <div className="flex flex-wrap items-center gap-2">
            <span dir="auto" className="text-base font-extrabold">
              {query}
            </span>
            {phonetic && (
              <span dir="ltr" className="text-xs font-mono text-[var(--text-muted)]">
                {phonetic}
              </span>
            )}
            {badgeLabel && <Badge variant="primary">{badgeLabel}</Badge>}
          </div>
        )}

        {/* Result or status */}
        {mode === 'ready' ? (
          <p dir="auto" className="text-sm leading-relaxed select-text">
            {translation}
          </p>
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

        {/* Actions */}
        <div className="flex items-center justify-end gap-1 pt-1.5 border-t border-[var(--border-subtle)]">
          <Button
            size="sm"
            variant="ghost"
            disabled={!query}
            onClick={() => {
              const isAr = /[\u0600-\u06FF]/.test(query);
              void speakText(query, isAr ? 'ar' : 'en').then((ok) => {
                if (!ok && isAr) {
                  pushToast(
                    'لا يوجد صوت عربي مثبّت في Windows حالياً.',
                    'warning'
                  );
                }
              });
            }}
          >
            <Volume2 className="w-3.5 h-3.5" />
          </Button>
          <Button size="sm" variant="ghost" disabled={!translation} onClick={handleCopy}>
            <Copy className="w-3.5 h-3.5" />
          </Button>
          <Button
            size="sm"
            variant="ghost"
            disabled={mode !== 'ready'}
            onClick={() => setIsFav(!isFav)}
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
