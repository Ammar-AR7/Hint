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
  openMainWindow,
  searchDictionary,
  speakText,
  translateText,
} from '@/hooks/useHintIpc';

export const TranslationPopup: React.FC = () => {
  const { language, pushToast } = useAppStore();
  const t = getTranslations(language);

  const [query, setQuery] = useState('idle');
  const [translation, setTranslation] = useState('خامل، عاطل، غير نشط، في وضع السكون');
  const [phonetic, setPhonetic] = useState('/ˈaɪ.dəl/');
  const [badgeLabel, setBadgeLabel] = useState('[adj]');
  const [isFav, setIsFav] = useState(false);

  const runLookup = async (text: string) => {
    const clean = text.trim();
    if (!clean) return;
    setQuery(clean);
    setTranslation(language === 'ar' ? 'جارٍ الترجمة...' : 'Translating...');
    const isArabic = /[\u0600-\u06FF]/.test(clean);
    const dict = await searchDictionary(clean, 'all');
    if (dict.acronymEntry) {
      const first = dict.acronymEntry.meanings[0];
      setTranslation(`${first.arTranslation} (${first.fullForm})`);
      setBadgeLabel(first.domainAr);
      setPhonetic('');
      return;
    }
    if (dict.dictionaryEntry && clean.split(/\s+/).length <= 3) {
      const first = dict.dictionaryEntry.exactSenses[0];
      setTranslation(first.arTranslation);
      setBadgeLabel(`[${first.pos}]`);
      setPhonetic(dict.dictionaryEntry.phonetic ?? '');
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
  };

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const q = params.get('q');
    if (q) void runLookup(q);

    // Direct global hook called by Rust win.eval for zero-race text delivery
    (window as unknown as { __hintTranslate?: (t: string) => void }).__hintTranslate = (
      text: string
    ) => {
      if (text && text.trim()) void runLookup(text);
    };

    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    void listen<{ text: string }>('hint://instant-translate-text', (event) => {
      if (event.payload?.text) {
        void runLookup(event.payload.text);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
      delete (window as unknown as { __hintTranslate?: (t: string) => void }).__hintTranslate;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleCopy = async () => {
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

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        void handleClose();
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  return (
    <div
      dir={language === 'ar' ? 'rtl' : 'ltr'}
      className="w-screen h-screen p-2 flex items-start justify-center bg-transparent"
    >
      <div className="w-full max-w-[380px] rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xl p-3.5 space-y-2.5 text-[var(--text-primary)]">
        {/* Draggable Header */}
        <div
          data-tauri-drag-region
          className="flex items-center justify-between gap-2 cursor-move select-none"
        >
          <div data-tauri-drag-region className="flex items-center gap-1.5">
            <Sparkles className="w-3.5 h-3.5 text-[var(--primary-color,#2B4C6F)]" />
            <span className="text-[11px] font-bold text-[var(--muted-text,#52606D)]">
              {t.floating.popupTitle}
            </span>
          </div>
          <div className="flex items-center gap-0.5">
            <button
              type="button"
              onClick={() => openMainWindow('translator')}
              title={t.floating.expandMain}
              className="p-1 rounded-lg hover:bg-slate-500/10 text-[var(--muted-text,#52606D)]"
            >
              <Maximize2 className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              onMouseDown={(e) => e.stopPropagation()}
              onClick={() => void handleClose()}
              title={t.common.close}
              className="p-1 rounded-lg hover:bg-slate-500/10 text-[var(--muted-text,#52606D)] cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        {/* Source word */}
        <div className="flex flex-wrap items-center gap-2">
          <span dir="auto" className="text-base font-extrabold">
            {query}
          </span>
          {phonetic && (
            <span dir="ltr" className="text-xs font-mono text-[var(--muted-text,#52606D)]">
              {phonetic}
            </span>
          )}
          <Badge variant="primary">{badgeLabel}</Badge>
        </div>

        {/* Result */}
        <p dir="auto" className="text-sm leading-relaxed select-text">
          {translation}
        </p>

        {/* Actions */}
        <div className="flex items-center justify-end gap-1 pt-1.5 border-t border-[var(--surface-border,#E5E0D5)]">
          <Button
            size="sm"
            variant="ghost"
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
          <Button size="sm" variant="ghost" onClick={handleCopy}>
            <Copy className="w-3.5 h-3.5" />
          </Button>
          <Button size="sm" variant="ghost" onClick={() => setIsFav(!isFav)}>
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
