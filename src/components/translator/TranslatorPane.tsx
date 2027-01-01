import React, { useEffect, useRef, useState } from 'react';
import {
  ArrowLeftRight,
  BookOpen,
  Copy,
  Download,
  ExternalLink,
  FileUp,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Star,
  Trash2,
  Volume2,
  X,
  Zap,
} from 'lucide-react';
import { Badge, Button, Card, ProgressBar, Switch, cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import {
  detectOppositeTargetLang,
  exportDocument,
  extractDocument,
  isTauriRuntime,
  speakText,
  translateDocumentPage,
  translateText,
  useTtsCapabilities,
  type DocumentSegment,
} from '@/hooks/useHintIpc';
import { invoke } from '@tauri-apps/api/core';
import type { LangCode, ModelTierId, TranslationResult } from '@/types';

const ACCEPTED_EXT = ['txt', 'md', 'docx', 'pptx', 'pdf'];
const IMAGE_EXT = ['png', 'jpg', 'jpeg', 'webp', 'bmp'];

export const TranslatorPane: React.FC = () => {
  const {
    language,
    arabicFont,
    englishFont,
    smartRouting,
    codeShield,
    activeModelId,
    pendingTranslatorText,
    setPendingTranslatorText,
    setPendingDictionaryQuery,
    setActiveTab,
    setSmartRouting,
    setCodeShield,
    addHistoryItem,
    pushToast,
  } = useAppStore();
  const t = getTranslations(language);
  const ttsCaps = useTtsCapabilities();

  const [sourceLang, setSourceLang] = useState<LangCode>('auto');
  const [targetLang, setTargetLang] = useState<'ar' | 'en'>('ar');
  const [docFont, setDocFont] = useState<string>(arabicFont || 'Noto Sans Arabic');
  const [docFontScale, setDocFontScale] = useState<number>(100);
  const [inputText, setInputText] = useState('');
  const [result, setResult] = useState<TranslationResult | null>(null);
  const [loading, setLoading] = useState(false);
  const [isDragging, setIsDragging] = useState(false);
  const [activeFile, setActiveFile] = useState<{
    name: string;
    path?: string;
    ext: string;
    progress: number;
    segments: DocumentSegment[];
    doneCount: number;
    totalCount: number;
    statusText: string;
  } | null>(null);
  const [isFavorited, setIsFavorited] = useState(false);
  const [autoTranslate, setAutoTranslate] = useState<boolean>(() => {
    try {
      return localStorage.getItem('hint-auto-translate') === 'true';
    } catch {
      return false;
    }
  });
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const advancedRef = useRef<HTMLDivElement | null>(null);
  const translateReqIdRef = useRef(0);
  const fileJobIdRef = useRef(0);
  const lastTranslatedKeyRef = useRef('');

  useEffect(() => {
    try {
      localStorage.setItem('hint-auto-translate', String(autoTranslate));
    } catch {
      // ignore storage errors
    }
  }, [autoTranslate]);

  useEffect(() => {
    if (!advancedOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (advancedRef.current && !advancedRef.current.contains(e.target as Node)) {
        setAdvancedOpen(false);
      }
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setAdvancedOpen(false);
    };
    document.addEventListener('mousedown', onPointerDown);
    document.addEventListener('keydown', onKeyDown);
    return () => {
      document.removeEventListener('mousedown', onPointerDown);
      document.removeEventListener('keydown', onKeyDown);
    };
  }, [advancedOpen]);

  useEffect(() => {
    if (pendingTranslatorText) {
      setInputText(pendingTranslatorText);
      setPendingTranslatorText('');
    }
  }, [pendingTranslatorText, setPendingTranslatorText]);

  const handleSpeak = async (text: string, lang: 'ar' | 'en') => {
    await speakText(text, lang);
  };

  const handleCancelOrClearFile = () => {
    const wasRunning = activeFile != null && activeFile.progress < 100;
    fileJobIdRef.current += 1;
    setActiveFile(null);
    if (wasRunning) {
      pushToast(
        language === 'ar' ? 'تم إلغاء ترجمة الملف' : 'File translation cancelled',
        'info'
      );
    }
  };

  const handleSwap = () => {
    const prevSource = sourceLang === 'auto' ? (targetLang === 'ar' ? 'en' : 'ar') : sourceLang;
    setSourceLang(targetLang);
    setTargetLang(prevSource);
    if (result?.translatedText) {
      setInputText(result.translatedText);
      setResult(null);
    }
  };

  const handleTranslate = async (overrideText?: string) => {
    const clean = (overrideText ?? inputText).trim();
    if (!clean) return;
    const reqId = ++translateReqIdRef.current;
    const key = `${clean}|${sourceLang}|${targetLang}|${codeShield}|${smartRouting}`;
    lastTranslatedKeyRef.current = key;
    setLoading(true);
    setIsFavorited(false);
    try {
      const res = await translateText({
        text: clean,
        sourceLang,
        targetLang,
        tier: (activeModelId as ModelTierId | undefined) ?? undefined,
        smartRouting,
        codeShield,
        source: 'pane',
      });
      if (reqId !== translateReqIdRef.current) return;
      setResult(res);
      addHistoryItem({
        id: Date.now(),
        sourceText: res.sourceText,
        translatedText: res.translatedText,
        sourceLang: res.detectedLang,
        targetLang: res.targetLang,
        source: 'pane',
        engineUsed: res.engineUsed,
        isFavorite: false,
        createdAt: new Date().toISOString(),
      });
    } finally {
      if (reqId === translateReqIdRef.current) {
        setLoading(false);
      }
    }
  };

  useEffect(() => {
    if (!autoTranslate) return;
    const clean = inputText.trim();
    if (!clean) {
      lastTranslatedKeyRef.current = '';
      return;
    }
    const key = `${clean}|${sourceLang}|${targetLang}|${codeShield}|${smartRouting}`;
    if (key === lastTranslatedKeyRef.current) return;
    const timer = window.setTimeout(() => {
      void handleTranslate(clean);
    }, 450);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoTranslate, inputText, sourceLang, targetLang, codeShield, smartRouting]);

  const handleCopy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      pushToast(t.common.copied, 'success');
    } catch {
      pushToast(text.slice(0, 24), 'info');
    }
  };

  const processLocalPath = async (path: string) => {
    const name = path.split(/[\\/]/).pop() || path;
    const ext = name.split('.').pop()?.toLowerCase() ?? '';

    if (IMAGE_EXT.includes(ext)) {
      pushToast(
        language === 'ar' ? `جارٍ قراءة النص من الصورة: ${name}` : `Reading OCR from ${name}`,
        'info'
      );
      try {
        const ocr = await invoke<{ text: string; error?: string | null }>('ocr_image_file', {
          path,
        });
        if (ocr.text && ocr.text.trim()) {
          setInputText(ocr.text.trim());
          pushToast(
            language === 'ar' ? 'تم استخراج النص من الصورة بنجاح' : 'Image text extracted',
            'success'
          );
          await handleTranslate(ocr.text.trim());
        } else {
          pushToast(
            ocr.error || (language === 'ar' ? 'لم يُعثر على نص في الصورة' : 'No text found in image'),
            'warning'
          );
        }
      } catch (err) {
        pushToast(String(err), 'error');
      }
      return;
    }

    if (!ACCEPTED_EXT.includes(ext)) {
      pushToast(`${name}: ${t.translator.dropHint}`, 'warning');
      return;
    }

    const jobId = ++fileJobIdRef.current;

    setActiveFile({
      name,
      path,
      ext,
      progress: 5,
      segments: [],
      doneCount: 0,
      totalCount: 0,
      statusText:
        language === 'ar'
          ? 'جارٍ استخراج النص وتنسيق الصفحات...'
          : 'Extracting pages and visual layout...',
    });

    const preview = await extractDocument(path);
    if (fileJobIdRef.current !== jobId) return;
    if (!preview || preview.segments.length === 0) {
      setActiveFile(null);
      pushToast(
        language === 'ar'
          ? `تعذّر استخراج نص من الملف: ${name}`
          : `Failed extracting text from ${name}`,
        'error'
      );
      return;
    }

    const total = preview.segments.length;
    const nonEmptyCount = preview.segments.filter((s) => s.original.trim().length > 0).length;
    if (nonEmptyCount === 0) {
      setActiveFile({
        name,
        path,
        ext,
        progress: 100,
        segments: preview.segments,
        doneCount: 0,
        totalCount: total,
        statusText:
          preview.notice ||
          (language === 'ar'
            ? 'الملف مصوّر ولا يحتوي نصاً قابلاً للاستخراج. جرّب فتحه في معاينة PDF.'
            : 'Scanned file has no extractable text.'),
      });
      if (preview.notice) pushToast(preview.notice, 'warning');
      return;
    }

    const autoDocTarget = detectOppositeTargetLang(preview.segments);
    const updated: DocumentSegment[] = preview.segments.map((s) => ({ ...s }));
    setActiveFile({
      name,
      path,
      ext,
      progress: 10,
      segments: [...updated],
      doneCount: 0,
      totalCount: total,
      statusText:
        language === 'ar'
          ? `جارٍ ترجمة 0 من ${total} صفحة/جزء (${autoDocTarget === 'ar' ? 'إلى العربية' : 'إلى الإنجليزية'})...`
          : `Translating 0 of ${total} (${autoDocTarget.toUpperCase()})...`,
    });

    let done = 0;
    for (let i = 0; i < updated.length; i++) {
      if (fileJobIdRef.current !== jobId) return;
      const seg = updated[i];
      if (seg.original.trim()) {
        const translatedSeg = await translateDocumentPage(seg, autoDocTarget);
        if (fileJobIdRef.current !== jobId) return;
        updated[i] = translatedSeg;
      }
      done += 1;
      const pct = Math.min(100, Math.round(10 + (done / total) * 90));
      setActiveFile({
        name,
        path,
        ext,
        progress: pct,
        segments: [...updated],
        doneCount: done,
        totalCount: total,
        statusText:
          done === total
            ? language === 'ar'
              ? `اكتملت ترجمة جميع الصفحات/الأجزاء (${total}/${total})`
              : `Completed translating all ${total} pages/segments`
            : language === 'ar'
              ? `جارٍ ترجمة ${done} من ${total}...`
              : `Translating ${done} of ${total}...`,
      });
    }

    if (fileJobIdRef.current !== jobId) return;
    pushToast(
      language === 'ar' ? `تمت ترجمة الملف: ${name}` : `Translated file: ${name}`,
      'success'
    );
  };

  const handleBrowserFile = async (file: File) => {
    const ext = file.name.split('.').pop()?.toLowerCase() ?? '';
    if (ext === 'txt' || ext === 'md') {
      const jobId = ++fileJobIdRef.current;
      const text = await file.text();
      if (fileJobIdRef.current !== jobId) return;
      setInputText(text);
      const parts = text
        .split(/\n{2,}/)
        .map((s) => s.trim())
        .filter(Boolean);
      const autoDocTarget = detectOppositeTargetLang(
        parts.map((p) => ({ original: p }))
      );
      const segs: DocumentSegment[] = [];
      for (let i = 0; i < parts.length; i++) {
        if (fileJobIdRef.current !== jobId) return;
        const res = await translateText({
          text: parts[i],
          sourceLang: 'auto',
          targetLang: autoDocTarget,
          source: 'doc',
        });
        if (fileJobIdRef.current !== jobId) return;
        segs.push({ index: i + 1, original: parts[i], translated: res.translatedText });
        setActiveFile({
          name: file.name,
          ext,
          progress: Math.round(((i + 1) / Math.max(1, parts.length)) * 100),
          segments: [...segs],
          doneCount: i + 1,
          totalCount: parts.length,
          statusText:
            i + 1 === parts.length
              ? language === 'ar'
                ? `اكتملت الترجمة (${parts.length}/${parts.length})`
                : `Done (${parts.length}/${parts.length})`
              : `${i + 1} / ${parts.length}`,
        });
      }
      return;
    }
    pushToast(
      language === 'ar'
        ? 'للملفات من نوع PDF / DOCX / PPTX / صور استخدم زر "فتح ملف" أو اسحب الملف إلى نافذة Hint.'
        : 'Use Open File or drag directly onto the Hint window for PDF/DOCX/PPTX/images.',
      'info'
    );
  };

  const handlePickFileClick = async () => {
    if (isTauriRuntime()) {
      try {
        const { open } = await import('@tauri-apps/plugin-dialog');
        const selected = await open({
          multiple: false,
          filters: [
            {
              name: 'Documents & Images',
              extensions: [...ACCEPTED_EXT, ...IMAGE_EXT],
            },
          ],
        });
        if (!selected || Array.isArray(selected)) return;
        await processLocalPath(selected);
      } catch (err) {
        pushToast(String(err), 'error');
      }
      return;
    }
    const el = document.getElementById('hint-translator-file-input') as HTMLInputElement | null;
    el?.click();
  };

  useEffect(() => {
    const onNativeDrop = (ev: Event) => {
      if (useAppStore.getState().activeTab !== 'translator') return;
      const detail = (ev as CustomEvent<{ paths: string[] }>).detail;
      const p = detail?.paths?.[0];
      if (!p) return;
      void processLocalPath(p);
    };
    window.addEventListener('hint-native-file-drop', onNativeDrop);
    return () => window.removeEventListener('hint-native-file-drop', onNativeDrop);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [targetLang, activeModelId, smartRouting, codeShield, language]);

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    setIsDragging(false);
    const file = e.dataTransfer.files?.[0];
    if (file) void handleBrowserFile(file);
  };

  const handlePaste = (e: React.ClipboardEvent) => {
    const items = e.clipboardData?.items;
    if (!items) return;
    for (const item of Array.from(items)) {
      if (item.type.startsWith('image/')) {
        e.preventDefault();
        pushToast(t.translator.ocrFromPaste, 'info');
        return;
      }
    }
  };

  const handleExport = async (
    mode: 'bilingual' | 'translated_only',
    format: 'docx' | 'pdf'
  ) => {
    if (!activeFile || activeFile.segments.length === 0) return;
    const out = await exportDocument(
      activeFile.name,
      { mode, format },
      activeFile.segments,
      { arabicFont: docFont, englishFont, fontScalePct: docFontScale }
    );
    if (out) {
      pushToast(
        language === 'ar' ? `تم حفظ الملف: ${out}` : `Saved: ${out}`,
        'success'
      );
    }
  };

  return (
    <div
      className="space-y-4"
      onDragOver={(e) => {
        e.preventDefault();
        setIsDragging(true);
      }}
      onDragLeave={() => setIsDragging(false)}
      onDrop={handleDrop}
    >
      <input
        id="hint-translator-file-input"
        type="file"
        className="hidden"
        accept=".txt,.md,.docx,.pptx,.pdf,image/*"
        onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = '';
          if (f) void handleBrowserFile(f);
        }}
      />

      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-xl font-extrabold">{t.translator.title}</h2>
          <p className="text-xs text-[var(--muted-text,#52606D)] mt-0.5">
            {t.translator.subtitle}
          </p>
        </div>

        <div className="relative" ref={advancedRef}>
          <button
            type="button"
            onClick={() => setAdvancedOpen((v) => !v)}
            aria-expanded={advancedOpen}
            className={cn(
              'inline-flex items-center gap-2 px-3.5 py-2 rounded-xl text-xs font-semibold border transition-colors',
              advancedOpen
                ? 'bg-[var(--primary-soft)] text-[var(--brand-primary)] border-[var(--brand-primary)]/40'
                : 'bg-[var(--bg-surface)] text-[var(--text-primary)] border-[var(--border-subtle)] hover:bg-slate-500/10'
            )}
          >
            <SlidersHorizontal className="w-3.5 h-3.5 text-[var(--brand-primary)]" />
            <span>{t.translator.advancedOptions}</span>
            <span className="inline-flex items-center justify-center px-1.5 py-0.5 rounded-md text-[10px] font-bold bg-[var(--primary-soft)] text-[var(--brand-primary)] tabular-nums">
              {Number(codeShield) + Number(smartRouting)}/2
            </span>
          </button>

          {advancedOpen && (
            <div className="absolute end-0 mt-2 w-80 max-w-[calc(100vw-2rem)] z-40 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xl p-4 space-y-4">
              <div className="flex items-start gap-2.5">
                <div className="w-7 h-7 rounded-lg bg-[var(--brand-secondary)]/15 text-[var(--brand-secondary)] flex items-center justify-center shrink-0 mt-0.5">
                  <ShieldCheck className="w-4 h-4" />
                </div>
                <div className="flex-1 min-w-0">
                  <Switch
                    checked={codeShield}
                    onChange={setCodeShield}
                    label={t.translator.codeShield}
                    description={t.translator.codeShieldDesc}
                    className="w-full"
                  />
                </div>
              </div>

              <div className="border-t border-[var(--border-subtle)] pt-3.5 flex items-start gap-2.5">
                <div className="w-7 h-7 rounded-lg bg-[var(--brand-primary)]/15 text-[var(--brand-primary)] flex items-center justify-center shrink-0 mt-0.5">
                  <Sparkles className="w-4 h-4" />
                </div>
                <div className="flex-1 min-w-0">
                  <Switch
                    checked={smartRouting}
                    onChange={setSmartRouting}
                    label={t.translator.smartRouting}
                    description={t.translator.smartRoutingDesc}
                    className="w-full"
                  />
                </div>
              </div>
            </div>
          )}
        </div>
      </div>

      {/* Language selector bar */}
      <Card className="p-3 flex flex-wrap items-center justify-between gap-2">
        <select
          value={sourceLang}
          onChange={(e) => setSourceLang(e.target.value as LangCode)}
          className="h-9 px-3 rounded-xl border border-[var(--surface-border,#E5E0D5)] bg-transparent text-sm font-semibold focus:outline-none focus:ring-2 focus:ring-[var(--brand-primary)]/30"
        >
          <option value="auto">{t.translator.autoDetect}</option>
          <option value="en">{t.translator.english}</option>
          <option value="ar">{t.translator.arabic}</option>
        </select>

        <Button
          size="sm"
          variant="ghost"
          onClick={handleSwap}
          title={t.translator.swap}
        >
          <ArrowLeftRight className="w-4 h-4" />
          <span className="hidden sm:inline">{t.translator.swap}</span>
        </Button>

        <select
          value={targetLang}
          onChange={(e) => setTargetLang(e.target.value as 'ar' | 'en')}
          className="h-9 px-3 rounded-xl border border-[var(--surface-border,#E5E0D5)] bg-transparent text-sm font-semibold focus:outline-none focus:ring-2 focus:ring-[var(--brand-primary)]/30"
        >
          <option value="ar">{t.translator.arabic}</option>
          <option value="en">{t.translator.english}</option>
        </select>
      </Card>

      {/* Two-pane Translator */}
      <div
        className={cn(
          'grid grid-cols-1 lg:grid-cols-2 gap-4 transition-all',
          isDragging && 'ring-2 ring-[var(--primary-color,#2B4C6F)] rounded-2xl p-1'
        )}
      >
        {/* Source Pane */}
        <Card className="p-4 flex flex-col gap-3 min-h-[280px]">
          <div className="flex items-center justify-between">
            <span className="text-xs font-bold text-[var(--muted-text,#52606D)]">
              {t.translator.sourceLang}
            </span>
            {inputText && (
              <button
                type="button"
                onClick={() => {
                  setInputText('');
                  setResult(null);
                }}
                className="text-xs text-[var(--muted-text,#52606D)] hover:text-rose-500 inline-flex items-center gap-1"
              >
                <Trash2 className="w-3.5 h-3.5" />
                {t.translator.clearInput}
              </button>
            )}
          </div>

          <textarea
            value={inputText}
            onChange={(e) => setInputText(e.target.value)}
            onPaste={handlePaste}
            onKeyDown={(e) => {
              if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
                void handleTranslate();
              }
            }}
            placeholder={t.translator.inputPlaceholder}
            dir="auto"
            className="flex-1 w-full resize-none bg-transparent text-sm leading-relaxed focus:outline-none placeholder:text-[var(--muted-text,#52606D)]/60"
          />

          <div className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-[var(--surface-border,#E5E0D5)]">
            <div className="flex items-center gap-1.5">
              {(() => {
                const srcIsAr =
                  sourceLang === 'ar' ||
                  (sourceLang === 'auto' && /[\u0600-\u06FF]/.test(inputText));
                const canSpeak = srcIsAr ? ttsCaps.hasArabic : ttsCaps.hasEnglish;
                if (!canSpeak) return null;
                return (
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={!inputText}
                    onClick={() => void handleSpeak(inputText, srcIsAr ? 'ar' : 'en')}
                  >
                    <Volume2 className="w-3.5 h-3.5" />
                  </Button>
                );
              })()}
              <Button
                size="sm"
                variant="ghost"
                disabled={!inputText.trim()}
                onClick={() => {
                  setPendingDictionaryQuery(inputText.trim().split(/\s+/)[0]);
                  setActiveTab('dictionary');
                }}
                title={t.translator.sendToDictionary}
              >
                <BookOpen className="w-3.5 h-3.5" />
                <span className="hidden sm:inline">{t.translator.sendToDictionary}</span>
              </Button>
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <label className="inline-flex items-center gap-1.5 text-xs font-semibold text-[var(--text-muted)] hover:text-[var(--text-primary)] cursor-pointer select-none">
                <input
                  type="checkbox"
                  checked={autoTranslate}
                  onChange={(e) => setAutoTranslate(e.target.checked)}
                  className="w-3.5 h-3.5 rounded accent-[var(--brand-primary)] cursor-pointer"
                />
                <span>{t.translator.autoTranslate}</span>
              </label>

              <Button
                size="sm"
                loading={loading}
                disabled={!inputText.trim()}
                onClick={() => void handleTranslate()}
              >
                <Zap className="w-3.5 h-3.5" />
                {loading ? t.translator.translating : t.translator.translateBtn}
              </Button>
            </div>
          </div>
        </Card>

        {/* Output Pane */}
        <Card className="p-4 flex flex-col gap-3 min-h-[280px]">
          <div className="flex items-center justify-between gap-2">
            <span className="text-xs font-bold text-[var(--muted-text,#52606D)]">
              {t.translator.targetLang}
            </span>
            <div className="flex flex-wrap items-center gap-1.5">
              {result?.cacheHit && (
                <Badge variant="success">{t.translator.cacheHit}</Badge>
              )}
              {result && result.codeShieldCount > 0 && (
                <Badge variant="primary">
                  <ShieldCheck className="w-3 h-3" />
                  {result.codeShieldCount}
                </Badge>
              )}
              {result && (
                <Badge variant="neutral">
                  {result.latencyMs.toFixed(1)} ms
                </Badge>
              )}
            </div>
          </div>

          <div
            dir={targetLang === 'ar' ? 'rtl' : 'ltr'}
            className={cn(
              'flex-1 text-sm leading-relaxed whitespace-pre-wrap select-text space-y-2',
              !result && 'text-[var(--text-muted)]/60'
            )}
          >
            {result ? (
              <>
                <div>{result.translatedText}</div>
                {result.notice && (
                  <div className="mt-2 p-2.5 rounded-xl border border-[var(--brand-accent)]/30 bg-[var(--brand-accent)]/10 text-[11px] text-[var(--text-primary)]/85 leading-relaxed">
                    {result.notice}
                  </div>
                )}
              </>
            ) : (
              t.translator.outputPlaceholder
            )}
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-[var(--surface-border,#E5E0D5)]">
            <div className="flex items-center gap-1.5">
              <Button
                size="sm"
                variant="ghost"
                disabled={!result}
                onClick={() => result && handleCopy(result.translatedText)}
              >
                <Copy className="w-3.5 h-3.5" />
                {t.common.copy}
              </Button>
              {(() => {
                const outLang = result?.targetLang ?? targetLang;
                const canSpeak = outLang === 'ar' ? ttsCaps.hasArabic : ttsCaps.hasEnglish;
                if (!canSpeak) return null;
                return (
                  <Button
                    size="sm"
                    variant="ghost"
                    disabled={!result}
                    onClick={() => result && void handleSpeak(result.translatedText, result.targetLang)}
                  >
                    <Volume2 className="w-3.5 h-3.5" />
                    {t.common.speak}
                  </Button>
                );
              })()}
              <Button
                size="sm"
                variant="ghost"
                disabled={!result}
                onClick={() => {
                  setIsFavorited(!isFavorited);
                  pushToast(
                    !isFavorited ? t.common.favorite : t.common.unfavorite,
                    'success'
                  );
                }}
              >
                <Star
                  className={cn(
                    'w-3.5 h-3.5',
                    isFavorited && 'fill-[var(--brand-accent)] text-[var(--brand-accent)]'
                  )}
                />
              </Button>
            </div>

            {result?.engineUsed && (
              <span className="text-[11px] font-mono text-[var(--muted-text,#52606D)]">
                {result.engineUsed}
              </span>
            )}
          </div>
        </Card>
      </div>

      {/* Drag & Drop File Zone + Real Dual Export */}
      <Card
        className={cn(
          'p-4 border-dashed flex flex-col sm:flex-row items-center justify-between gap-4',
          isDragging && 'border-[var(--primary-color,#2B4C6F)] bg-[var(--brand-primary)]/5'
        )}
      >
        <div className="flex items-center gap-3">
          <div className="w-10 h-10 rounded-xl bg-[var(--primary-soft,rgba(43,76,111,0.10))] text-[var(--primary-color,#2B4C6F)] flex items-center justify-center shrink-0">
            <FileUp className="w-5 h-5" />
          </div>
          <div>
            <p className="text-sm font-bold">{t.translator.dropTitle}</p>
            <p className="text-xs text-[var(--muted-text,#52606D)]">
              {t.translator.dropHint}
            </p>
          </div>
        </div>

        <Button size="sm" variant="outline" onClick={() => void handlePickFileClick()}>
          <FileUp className="w-3.5 h-3.5" />
          {t.pdf.openFile}
        </Button>
      </Card>

      {activeFile && (
        <Card className="p-4 space-y-3">
          <div className="flex items-start justify-between gap-3">
            <div className="flex-1 min-w-0">
              <ProgressBar
                value={activeFile.progress}
                label={`${activeFile.name} — ${activeFile.statusText}`}
                variant={activeFile.progress === 100 ? 'success' : 'primary'}
              />
            </div>
            <Button
              size="sm"
              variant={activeFile.progress < 100 ? 'outline' : 'ghost'}
              onClick={handleCancelOrClearFile}
              className={
                activeFile.progress < 100
                  ? 'text-rose-600 dark:text-rose-400 border-rose-500/30 hover:bg-rose-500/10 shrink-0'
                  : 'shrink-0'
              }
            >
              <X className="w-3.5 h-3.5" />
              {activeFile.progress < 100
                ? language === 'ar'
                  ? 'إلغاء الترجمة'
                  : 'Cancel'
                : language === 'ar'
                  ? 'إغلاق / ملف آخر'
                  : 'Clear / New'}
            </Button>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <select
              value={docFont}
              onChange={(e) => setDocFont(e.target.value)}
              title={language === 'ar' ? 'خط التصدير' : 'Export font'}
              className="h-8 px-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs font-semibold focus:outline-none focus:ring-2 focus:ring-[var(--brand-primary)]/30"
            >
              <option value="Noto Sans Arabic">Noto Sans Arabic</option>
              <option value="IBM Plex Sans Arabic">IBM Plex Sans Arabic</option>
              <option value="Cairo">Cairo</option>
              <option value="Tajawal">Tajawal</option>
              <option value="Amiri">Amiri</option>
              <option value="Segoe UI">Segoe UI</option>
              <option value="Tahoma">Tahoma</option>
            </select>
            <select
              value={docFontScale}
              onChange={(e) => setDocFontScale(Number(e.target.value))}
              title={language === 'ar' ? 'حجم خط التصدير' : 'Export font size'}
              className="h-8 px-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs font-semibold tabular-nums focus:outline-none focus:ring-2 focus:ring-[var(--brand-primary)]/30"
            >
              <option value={85}>85%</option>
              <option value={100}>100%</option>
              <option value={115}>115%</option>
              <option value={125}>125%</option>
            </select>
            <Button
              size="sm"
              variant="secondary"
              disabled={activeFile.progress < 100 || activeFile.segments.length === 0}
              onClick={() => void handleExport('bilingual', 'docx')}
            >
              <Download className="w-3.5 h-3.5" />
              {language === 'ar' ? 'تصدير ثنائي (Word)' : 'Bilingual (DOCX)'}
            </Button>
            <Button
              size="sm"
              variant="outline"
              disabled={activeFile.progress < 100 || activeFile.segments.length === 0}
              onClick={() => void handleExport('translated_only', 'docx')}
            >
              <Download className="w-3.5 h-3.5" />
              {language === 'ar' ? 'المترجم فقط (Word)' : 'Translated (DOCX)'}
            </Button>
            <Button
              size="sm"
              variant="outline"
              disabled={activeFile.progress < 100 || activeFile.segments.length === 0}
              onClick={() => void handleExport('bilingual', 'pdf')}
            >
              <Download className="w-3.5 h-3.5" />
              {language === 'ar' ? 'تصدير ثنائي (PDF/HTML)' : 'Bilingual (PDF/HTML)'}
            </Button>
            <Button
              size="sm"
              variant="outline"
              disabled={activeFile.progress < 100 || activeFile.segments.length === 0}
              onClick={() => void handleExport('translated_only', 'pdf')}
            >
              <Download className="w-3.5 h-3.5" />
              {language === 'ar' ? 'المترجم فقط (PDF/HTML)' : 'Translated (PDF/HTML)'}
            </Button>
            {activeFile.path && (
              <Button
                size="sm"
                variant="ghost"
                onClick={() => {
                  const targetPath = activeFile.path!;
                  setActiveTab('pdf');
                  window.setTimeout(() => {
                    window.dispatchEvent(
                      new CustomEvent('hint-native-file-drop', {
                        detail: { paths: [targetPath] },
                      })
                    );
                  }, 60);
                }}
              >
                <ExternalLink className="w-3.5 h-3.5" />
                {language === 'ar' ? 'فتح في المعاينة الجانبية' : 'Open Side-by-Side'}
              </Button>
            )}
          </div>
        </Card>
      )}
    </div>
  );
};
