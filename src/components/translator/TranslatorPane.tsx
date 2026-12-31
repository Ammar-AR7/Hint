import React, { useEffect, useState } from 'react';
import {
  ArrowLeftRight,
  BookOpen,
  Copy,
  Download,
  FileUp,
  Info,
  ShieldCheck,
  Sparkles,
  Star,
  Trash2,
  Volume2,
  Zap,
} from 'lucide-react';
import { Badge, Button, Card, ProgressBar, cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import { exportDocument, speakText, translateText } from '@/hooks/useHintIpc';
import type { LangCode, TranslationResult } from '@/types';

const ACCEPTED_EXT = ['txt', 'md', 'docx', 'pptx', 'pdf'];

export const TranslatorPane: React.FC = () => {
  const {
    language,
    smartRouting,
    codeShield,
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

  const [sourceLang, setSourceLang] = useState<LangCode>('auto');
  const [targetLang, setTargetLang] = useState<'ar' | 'en'>('ar');
  const [inputText, setInputText] = useState('');
  const [result, setResult] = useState<TranslationResult | null>(null);
  const [loading, setLoading] = useState(false);
  const [isDragging, setIsDragging] = useState(false);
  const [activeFile, setActiveFile] = useState<{ name: string; progress: number } | null>(null);
  const [isFavorited, setIsFavorited] = useState(false);

  useEffect(() => {
    if (pendingTranslatorText) {
      setInputText(pendingTranslatorText);
      setPendingTranslatorText('');
    }
  }, [pendingTranslatorText, setPendingTranslatorText]);

  const handleSwap = () => {
    const prevSource = sourceLang === 'auto' ? (targetLang === 'ar' ? 'en' : 'ar') : sourceLang;
    setSourceLang(targetLang);
    setTargetLang(prevSource);
    if (result?.translatedText) {
      setInputText(result.translatedText);
      setResult(null);
    }
  };

  const handleTranslate = async () => {
    const clean = inputText.trim();
    if (!clean) return;
    setLoading(true);
    setIsFavorited(false);
    try {
      const res = await translateText({
        text: clean,
        sourceLang,
        targetLang,
        smartRouting,
        codeShield,
        source: 'pane',
      });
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
      setLoading(false);
    }
  };

  const handleCopy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      pushToast(t.common.copied, 'success');
    } catch {
      pushToast(text.slice(0, 24), 'info');
    }
  };

  const handleFileSelected = (file: File) => {
    const ext = file.name.split('.').pop()?.toLowerCase() ?? '';
    if (file.type.startsWith('image/')) {
      pushToast(t.translator.ocrFromPaste, 'info');
      setInputText(`[OCR] ${file.name}`);
      return;
    }
    if (!ACCEPTED_EXT.includes(ext)) {
      pushToast(`${file.name}: ${t.translator.dropHint}`, 'warning');
      return;
    }
    setActiveFile({ name: file.name, progress: 25 });
    setTimeout(() => setActiveFile({ name: file.name, progress: 70 }), 250);
    setTimeout(() => {
      setActiveFile({ name: file.name, progress: 100 });
      pushToast(`${file.name}`, 'success');
    }, 550);
  };

  const handleDrop = (e: React.DragEvent) => {
    e.preventDefault();
    setIsDragging(false);
    const file = e.dataTransfer.files?.[0];
    if (file) handleFileSelected(file);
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

  const handleExport = async (mode: 'bilingual' | 'translated_only') => {
    if (!activeFile) return;
    const out = await exportDocument(activeFile.name, { mode, format: 'docx' });
    if (out) pushToast(out, 'success');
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
      {/* Header */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-xl font-extrabold">{t.translator.title}</h2>
          <p className="text-xs text-[var(--muted-text,#64748b)] mt-0.5">
            {t.translator.subtitle}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => setCodeShield(!codeShield)}
            title={t.translator.codeShieldDesc}
            className={cn(
              'inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-xs font-semibold border transition-colors',
              codeShield
                ? 'bg-emerald-500/10 text-emerald-600 dark:text-emerald-400 border-emerald-500/30'
                : 'bg-slate-500/5 text-[var(--muted-text,#64748b)] border-[var(--surface-border,#e2e6f0)]'
            )}
          >
            <ShieldCheck className="w-3.5 h-3.5" />
            <span>{t.translator.codeShield}</span>
          </button>

          <button
            type="button"
            onClick={() => setSmartRouting(!smartRouting)}
            title={t.translator.smartRoutingDesc}
            className={cn(
              'inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full text-xs font-semibold border transition-colors',
              smartRouting
                ? 'bg-teal-500/10 text-teal-600 dark:text-teal-400 border-teal-500/30'
                : 'bg-slate-500/5 text-[var(--muted-text,#64748b)] border-[var(--surface-border,#e2e6f0)]'
            )}
          >
            <Sparkles className="w-3.5 h-3.5" />
            <span>{t.translator.smartRouting}</span>
          </button>
        </div>
      </div>

      {/* No Language Model Notice Banner */}
      <div className="flex items-start gap-3 p-3.5 rounded-2xl border border-amber-500/30 bg-amber-500/10 text-xs">
        <Info className="w-4 h-4 text-amber-500 shrink-0 mt-0.5" />
        <div className="flex-1">
          <span className="font-bold text-amber-700 dark:text-amber-300">
            {t.translator.noModelBannerTitle}:{' '}
          </span>
          <span className="text-[var(--foreground,#0f172a)]/85">
            {t.translator.noModelBannerDesc}
          </span>
        </div>
        <Button
          size="sm"
          variant="outline"
          onClick={() => setActiveTab('models')}
        >
          {t.nav.models}
        </Button>
      </div>

      {/* Language selector bar */}
      <Card className="p-3 flex flex-wrap items-center justify-between gap-2">
        <select
          value={sourceLang}
          onChange={(e) => setSourceLang(e.target.value as LangCode)}
          className="h-9 px-3 rounded-xl border border-[var(--surface-border,#e2e6f0)] bg-transparent text-sm font-semibold focus:outline-none focus:ring-2 focus:ring-teal-500/30"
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
          className="h-9 px-3 rounded-xl border border-[var(--surface-border,#e2e6f0)] bg-transparent text-sm font-semibold focus:outline-none focus:ring-2 focus:ring-teal-500/30"
        >
          <option value="ar">{t.translator.arabic}</option>
          <option value="en">{t.translator.english}</option>
        </select>
      </Card>

      {/* Two-pane Translator */}
      <div
        className={cn(
          'grid grid-cols-1 lg:grid-cols-2 gap-4 transition-all',
          isDragging && 'ring-2 ring-[var(--primary-color,#0d9488)] rounded-2xl p-1'
        )}
      >
        {/* Source Pane */}
        <Card className="p-4 flex flex-col gap-3 min-h-[280px]">
          <div className="flex items-center justify-between">
            <span className="text-xs font-bold text-[var(--muted-text,#64748b)]">
              {t.translator.sourceLang}
            </span>
            {inputText && (
              <button
                type="button"
                onClick={() => {
                  setInputText('');
                  setResult(null);
                }}
                className="text-xs text-[var(--muted-text,#64748b)] hover:text-rose-500 inline-flex items-center gap-1"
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
                handleTranslate();
              }
            }}
            placeholder={t.translator.inputPlaceholder}
            dir="auto"
            className="flex-1 w-full resize-none bg-transparent text-sm leading-relaxed focus:outline-none placeholder:text-[var(--muted-text,#64748b)]/60"
          />

          <div className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-[var(--surface-border,#e2e6f0)]">
            <div className="flex items-center gap-1.5">
              <Button
                size="sm"
                variant="ghost"
                disabled={!inputText}
                onClick={() => speakText(inputText, sourceLang === 'ar' ? 'ar' : 'en')}
              >
                <Volume2 className="w-3.5 h-3.5" />
              </Button>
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

            <Button
              size="sm"
              loading={loading}
              disabled={!inputText.trim()}
              onClick={handleTranslate}
            >
              <Zap className="w-3.5 h-3.5" />
              {loading ? t.translator.translating : t.translator.translateBtn}
            </Button>
          </div>
        </Card>

        {/* Output Pane */}
        <Card className="p-4 flex flex-col gap-3 min-h-[280px]">
          <div className="flex items-center justify-between gap-2">
            <span className="text-xs font-bold text-[var(--muted-text,#64748b)]">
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
              'flex-1 text-sm leading-relaxed whitespace-pre-wrap select-text',
              !result && 'text-[var(--muted-text,#64748b)]/60'
            )}
          >
            {result ? result.translatedText : t.translator.outputPlaceholder}
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-[var(--surface-border,#e2e6f0)]">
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
              <Button
                size="sm"
                variant="ghost"
                disabled={!result}
                onClick={() => result && speakText(result.translatedText, result.targetLang)}
              >
                <Volume2 className="w-3.5 h-3.5" />
                {t.common.speak}
              </Button>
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
                    isFavorited && 'fill-amber-400 text-amber-400'
                  )}
                />
              </Button>
            </div>

            {result?.engineUsed && (
              <span className="text-[11px] font-mono text-[var(--muted-text,#64748b)]">
                {result.engineUsed}
              </span>
            )}
          </div>
        </Card>
      </div>

      {/* Drag & Drop File Zone + Dual Export */}
      <Card
        className={cn(
          'p-4 border-dashed flex flex-col sm:flex-row items-center justify-between gap-4',
          isDragging && 'border-[var(--primary-color,#0d9488)] bg-teal-500/5'
        )}
      >
        <div className="flex items-center gap-3">
          <div className="w-10 h-10 rounded-xl bg-[var(--primary-soft,rgba(20,184,166,0.14))] text-[var(--primary-color,#0d9488)] flex items-center justify-center shrink-0">
            <FileUp className="w-5 h-5" />
          </div>
          <div>
            <p className="text-sm font-bold">{t.translator.dropTitle}</p>
            <p className="text-xs text-[var(--muted-text,#64748b)]">
              {t.translator.dropHint}
            </p>
          </div>
        </div>

        <label className="cursor-pointer shrink-0">
          <input
            type="file"
            className="hidden"
            accept=".txt,.md,.docx,.pptx,.pdf,image/*"
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) handleFileSelected(f);
            }}
          />
          <span className="inline-flex items-center gap-2 px-3.5 py-2 rounded-xl border border-[var(--surface-border,#e2e6f0)] text-xs font-semibold hover:bg-slate-500/10 transition-colors">
            <FileUp className="w-3.5 h-3.5" />
            {t.pdf.openFile}
          </span>
        </label>
      </Card>

      {activeFile && (
        <Card className="p-4 space-y-3">
          <ProgressBar
            value={activeFile.progress}
            label={`${t.translator.fileProgress}: ${activeFile.name}`}
            variant={activeFile.progress === 100 ? 'success' : 'primary'}
          />
          <div className="flex flex-wrap items-center gap-2">
            <Button
              size="sm"
              variant="secondary"
              disabled={activeFile.progress < 100}
              onClick={() => handleExport('bilingual')}
            >
              <Download className="w-3.5 h-3.5" />
              {t.translator.exportBilingual}
            </Button>
            <Button
              size="sm"
              variant="outline"
              disabled={activeFile.progress < 100}
              onClick={() => handleExport('translated_only')}
            >
              <Download className="w-3.5 h-3.5" />
              {t.translator.exportTranslatedOnly}
            </Button>
          </div>
        </Card>
      )}
    </div>
  );
};
