import React, { useEffect, useRef, useState } from 'react';
import {
  ArrowLeftRight,
  ChevronLeft,
  ChevronRight,
  Download,
  FileText,
  FileUp,
  Info,
  Link2,
  Loader2,
  ZoomIn,
  ZoomOut,
} from 'lucide-react';
import { Badge, Button, Card, EmptyState, Switch, cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import {
  exportDocument,
  extractDocument,
  isTauriRuntime,
  readDocumentBytes,
  translateText,
  type DocumentSegment,
} from '@/hooks/useHintIpc';

const SAMPLE_SEGMENTS: DocumentSegment[] = [
  {
    index: 1,
    original: `# Hint Desktop — Architecture Overview\n\n1. Zero-Bloat Native Core\nHint relies on Windows native OCR (\`Windows.Media.Ocr\`) and Speech Synthesis (\`Windows.Media.SpeechSynthesis\`) to keep the installer lightweight and responsive.\n\n2. Smart Model Routing\nWhen a local language model is installed, Hint routes short lookups to the instant SQLite FTS cache while reserving larger tiers for technical documents.\n\n3. Code Shield\n- Inline code snippets wrapped in backticks are preserved verbatim.\n- Fenced code blocks and URLs never lose syntax integrity.`,
    translated: `# تطبيق Hint لسطح المكتب — نظرة عامة على المعمارية\n\n1. نواة أصلية خفيفة بدون تضخم\nيعتمد Hint على محرك قراءة الصور الأصلي في Windows (\`Windows.Media.Ocr\`) ومحرك النطق الأصلي (\`Windows.Media.SpeechSynthesis\`) للحفاظ على مثبّت خفيف واستجابة فورية.\n\n2. التوجيه الذكي للنماذج\nعند تثبيت نموذج لغوي محلي، يوجّه Hint عمليات البحث القصيرة إلى ذاكرة SQLite FTS الفورية بينما يخصص الطبقات الأكبر للمستندات التقنية.\n\n3. درع الكود (Code Shield)\n- تُحفظ المقاطع البرمجية المحاطة بـ backticks كما هي تماماً.\n- الكتل البرمجية والروابط تحتفظ بسلامة صياغتها بالكامل.`,
  },
  {
    index: 2,
    original: `## Multi-Domain Acronym Resolver\nTechnical and medical documents frequently contain ambiguous acronyms such as AI, OS, and PR. Hint groups meanings by domain so users immediately see the relevant translation.\n\n## Dual Export Options\n- Bilingual side-by-side layout for review and study.\n- Translated-only layout ready for distribution in Arabic RTL.`,
    translated: `## محلّل الاختصارات متعدد المجالات\nتحتوي المستندات التقنية والطبية باستمرار على اختصارات متعددة المعاني مثل AI وOS وPR. يجمّع Hint المعاني حسب المجال ليصل المستخدم فوراً للترجمة الصحيحة.\n\n## خيارات التصدير المزدوج\n- وضع ثنائي اللغة للمراجعة والدراسة.\n- وضع النص المترجم فقط جاهزاً للنشر بالاتجاه العربي RTL.`,
  },
];

function renderInlineFormatting(text: string): React.ReactNode[] {
  const parts = text.split(/(`[^`]+`|\*\*[^*]+\*\*)/g);
  return parts.map((part, i) => {
    if (part.startsWith('`') && part.endsWith('`')) {
      return (
        <code
          key={i}
          dir="ltr"
          className="px-1.5 py-0.5 rounded bg-slate-500/15 font-mono text-[0.9em]"
        >
          {part.slice(1, -1)}
        </code>
      );
    }
    if (part.startsWith('**') && part.endsWith('**')) {
      return <strong key={i}>{part.slice(2, -2)}</strong>;
    }
    return <React.Fragment key={i}>{part}</React.Fragment>;
  });
}

const FormattedDocumentBlock: React.FC<{
  text: string;
  dir: 'ltr' | 'rtl';
  fontSizePx: number;
}> = ({ text, dir, fontSizePx }) => {
  const lines = text.split('\n');
  const nodes: React.ReactNode[] = [];
  let i = 0;

  while (i < lines.length) {
    const rawLine = lines[i];
    const line = rawLine.trim();

    if (line.startsWith('```')) {
      const lang = line.slice(3).trim();
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].trim().startsWith('```')) {
        codeLines.push(lines[i]);
        i += 1;
      }
      i += 1; // skip closing fence
      nodes.push(
        <div
          key={`code-${i}`}
          dir="ltr"
          className="rounded-xl border border-[var(--border-subtle)] bg-slate-900 text-slate-100 overflow-x-auto"
        >
          {lang && (
            <div className="px-3 py-1 text-[10px] font-mono uppercase tracking-wider text-slate-400 border-b border-slate-700/70">
              {lang}
            </div>
          )}
          <pre className="p-3 text-[0.85em] font-mono leading-relaxed whitespace-pre">
            <code>{codeLines.join('\n')}</code>
          </pre>
        </div>
      );
      continue;
    }

    if (!line) {
      nodes.push(<div key={`sp-${i}`} className="h-1.5" />);
    } else if (line.startsWith('### ')) {
      nodes.push(
        <h4
          key={`h4-${i}`}
          className="text-[1.05em] font-bold text-[var(--brand-secondary)] pt-1.5"
        >
          {renderInlineFormatting(line.slice(4))}
        </h4>
      );
    } else if (line.startsWith('## ')) {
      nodes.push(
        <h3
          key={`h3-${i}`}
          className="text-[1.15em] font-bold text-[var(--brand-primary)] pt-2 border-b border-[var(--border-subtle)] pb-1"
        >
          {renderInlineFormatting(line.slice(3))}
        </h3>
      );
    } else if (line.startsWith('# ')) {
      nodes.push(
        <h2
          key={`h2-${i}`}
          className="text-[1.3em] font-extrabold text-[var(--text-primary)] pb-1.5 border-b-2 border-[var(--brand-primary)]/30"
        >
          {renderInlineFormatting(line.slice(2))}
        </h2>
      );
    } else if (/^[-*•]\s+/.test(line)) {
      nodes.push(
        <div key={`ul-${i}`} className="flex items-start gap-2 ps-2">
          <span className="mt-2 w-1.5 h-1.5 rounded-full bg-[var(--brand-secondary)] shrink-0" />
          <p className="flex-1">{renderInlineFormatting(line.replace(/^[-*•]\s+/, ''))}</p>
        </div>
      );
    } else if (/^\d+\.\s+/.test(line)) {
      const match = line.match(/^(\d+\.)\s+(.*)$/);
      if (match) {
        nodes.push(
          <div key={`ol-${i}`} className="flex items-start gap-2 pt-1 font-semibold text-[var(--text-primary)]">
            <span className="text-[var(--brand-primary)] tabular-nums shrink-0">{match[1]}</span>
            <p className="flex-1">{renderInlineFormatting(match[2])}</p>
          </div>
        );
      } else {
        nodes.push(
          <p key={`p-${i}`} className="text-[var(--text-primary)]/90">
            {renderInlineFormatting(rawLine)}
          </p>
        );
      }
    } else {
      nodes.push(
        <p key={`p-${i}`} className="text-[var(--text-primary)]/90">
          {renderInlineFormatting(rawLine)}
        </p>
      );
    }
    i += 1;
  }

  return (
    <div dir={dir} style={{ fontSize: `${fontSizePx}px` }} className="space-y-2.5 leading-relaxed select-text">
      {nodes}
    </div>
  );
};

export const PdfSideBySide: React.FC = () => {
  const { language, pushToast } = useAppStore();
  const t = getTranslations(language);

  const [fileName, setFileName] = useState<string>('');
  const [fileType, setFileType] = useState<string>('');
  const [pdfUrl, setPdfUrl] = useState<string | null>(null);
  const [segments, setSegments] = useState<DocumentSegment[]>([]);
  const [notice, setNotice] = useState<string | null>(null);
  const [isSample, setIsSample] = useState(false);
  const [loading, setLoading] = useState(false);
  const [autoTranslating, setAutoTranslating] = useState(false);
  const [translatingProgress, setTranslatingProgress] = useState<{ done: number; total: number } | null>(null);
  const cancelAutoRef = useRef(false);

  const [pageIdx, setPageIdx] = useState(0);
  const [zoom, setZoom] = useState(100);
  const [syncedScroll, setSyncedScroll] = useState(true);
  const [swapped, setSwapped] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);

  const fileInputRef = useRef<HTMLInputElement>(null);
  const leftRef = useRef<HTMLDivElement>(null);
  const rightRef = useRef<HTMLDivElement>(null);
  const syncingRef = useRef(false);

  // Clean up Blob URLs on unmount or replacement
  useEffect(() => {
    return () => {
      if (pdfUrl) URL.revokeObjectURL(pdfUrl);
    };
  }, [pdfUrl]);

  const replacePdfUrl = (next: string | null) => {
    setPdfUrl((prev) => {
      if (prev) URL.revokeObjectURL(prev);
      return next;
    });
  };

  const handleLoadSample = () => {
    replacePdfUrl(null);
    setFileName('Hint_Architecture_Sample.md');
    setFileType('md');
    setSegments(SAMPLE_SEGMENTS);
    setPageIdx(0);
    setIsSample(true);
    setNotice(
      language === 'ar'
        ? 'تم تحميل معاينة نموذجية توضيحية. يمكنك فتح ملف PDF أو DOCX أو PPTX أو TXT أو MD حقيقي من جهازك.'
        : 'Loaded illustrative sample preview. Open a real PDF, DOCX, PPTX, TXT, or MD file from your device.'
    );
  };

  const translatePagesSequentially = async (initial: DocumentSegment[], startIdx = 0) => {
    cancelAutoRef.current = false;
    setAutoTranslating(true);
    const total = initial.length;
    let done = initial.filter((s) => s.translated.trim().length > 0).length;
    setTranslatingProgress({ done, total });

    // Translate active page first, then remaining pages in order
    const order: number[] = [];
    if (startIdx >= 0 && startIdx < total) order.push(startIdx);
    for (let i = 0; i < total; i++) {
      if (i !== startIdx) order.push(i);
    }

    const work = initial.map((s) => ({ ...s }));
    const targetLang = language === 'ar' ? 'ar' : 'en';

    for (const idx of order) {
      if (cancelAutoRef.current) break;
      const seg = work[idx];
      if (!seg.original.trim() || seg.translated.trim()) continue;
      try {
        const res = await translateText({
          text: seg.original,
          sourceLang: 'auto',
          targetLang,
          source: 'doc',
        });
        work[idx] = { ...seg, translated: res.translatedText };
        setSegments([...work]);
        done += 1;
        setTranslatingProgress({ done, total });
      } catch {
        // continue to next page cleanly
      }
    }
    setAutoTranslating(false);
  };

  const loadLocalPath = async (path: string) => {
    cancelAutoRef.current = true;
    setLoading(true);
    setIsSample(false);
    setTranslatingProgress(null);
    try {
      const name = path.split(/[\\/]/).pop() || path;
      const ext = name.split('.').pop()?.toLowerCase() || '';
      setFileName(name);
      setFileType(ext);
      setPageIdx(0);

      if (ext === 'pdf') {
        const bytes = await readDocumentBytes(path);
        if (bytes) {
          const copy = new Uint8Array(bytes.byteLength);
          copy.set(bytes);
          const blob = new Blob([copy], { type: 'application/pdf' });
          replacePdfUrl(URL.createObjectURL(blob));
        } else {
          replacePdfUrl(null);
        }
      } else {
        replacePdfUrl(null);
      }

      const preview = await extractDocument(path);
      const extracted = preview?.segments ?? [];
      setSegments(extracted);
      setNotice(preview?.notice ?? null);
      pushToast(name, 'success');

      if (extracted.some((s) => s.original.trim().length > 0)) {
        // Automatically start page-by-page translation in the background!
        setLoading(false);
        void translatePagesSequentially(extracted, 0);
        return;
      }
    } catch (err) {
      pushToast(String(err), 'error');
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    const onNativeDrop = (ev: Event) => {
      if (useAppStore.getState().activeTab !== 'pdf') return;
      const detail = (ev as CustomEvent<{ paths: string[] }>).detail;
      const p = detail?.paths?.[0];
      if (!p) return;
      const ext = p.split('.').pop()?.toLowerCase() ?? '';
      if (['pdf', 'docx', 'pptx', 'txt', 'md'].includes(ext)) {
        void loadLocalPath(p);
      }
    };
    window.addEventListener('hint-native-file-drop', onNativeDrop);
    return () => window.removeEventListener('hint-native-file-drop', onNativeDrop);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [language]);

  const handleOpenFile = async () => {
    if (isTauriRuntime()) {
      try {
        const { open } = await import('@tauri-apps/plugin-dialog');
        const selected = await open({
          multiple: false,
          filters: [
            { name: 'Documents', extensions: ['pdf', 'docx', 'pptx', 'txt', 'md'] },
          ],
        });
        if (!selected || Array.isArray(selected)) return;
        await loadLocalPath(selected);
      } catch (err) {
        pushToast(String(err), 'error');
      }
      return;
    }

    // Browser fallback
    fileInputRef.current?.click();
  };

  const handleBrowserFileChange = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const f = e.target.files?.[0];
    if (!f) return;
    e.target.value = '';
    setLoading(true);
    setIsSample(false);
    const ext = f.name.split('.').pop()?.toLowerCase() || '';
    setFileName(f.name);
    setFileType(ext);
    setPageIdx(0);
    try {
      if (ext === 'pdf') {
        replacePdfUrl(URL.createObjectURL(f));
        setSegments([{ index: 1, original: f.name, translated: '' }]);
        setNotice(
          language === 'ar'
            ? 'تم عرض ملف PDF في العارض المدمج.'
            : 'PDF loaded in built-in viewer.'
        );
      } else {
        replacePdfUrl(null);
        const text = await f.text();
        const parts = text
          .split(/\n{2,}/)
          .map((s) => s.trim())
          .filter(Boolean);
        setSegments(
          parts.map((p, i) => ({
            index: i + 1,
            original: p,
            translated: '',
          }))
        );
        setNotice(
          language === 'ar'
            ? 'تم استخراج النص بنجاح. شغّل نسخة سطح المكتب للترجمة المحلية وحفظ الملفات.'
            : 'Text extracted successfully.'
        );
      }
      pushToast(f.name, 'success');
    } catch (err) {
      pushToast(String(err), 'error');
    } finally {
      setLoading(false);
    }
  };

  const handleSyncScroll = (source: 'left' | 'right') => {
    if (!syncedScroll || syncingRef.current || fileType === 'pdf') return;
    const from = source === 'left' ? leftRef.current : rightRef.current;
    const to = source === 'left' ? rightRef.current : leftRef.current;
    if (!from || !to) return;
    syncingRef.current = true;
    const ratio = from.scrollTop / Math.max(1, from.scrollHeight - from.clientHeight);
    to.scrollTop = ratio * Math.max(1, to.scrollHeight - to.clientHeight);
    requestAnimationFrame(() => {
      syncingRef.current = false;
    });
  };

  const handleExport = async (
    mode: 'bilingual' | 'translated_only',
    format: 'pdf' | 'docx' | 'md'
  ) => {
    setExportOpen(false);
    if (!fileName || segments.length === 0) {
      pushToast(
        language === 'ar' ? 'افتح ملفاً أولاً قبل التصدير' : 'Open a file before exporting',
        'warning'
      );
      return;
    }
    const out = await exportDocument(fileName, { mode, format }, segments);
    if (out) {
      pushToast(
        language === 'ar'
          ? `تم التصدير بنجاح: ${out}`
          : `Exported successfully: ${out}`,
        'success'
      );
    } else {
      pushToast(
        language === 'ar' ? 'تم إلغاء التصدير أو تعذّر الحفظ' : 'Export cancelled or failed',
        'warning'
      );
    }
  };

  const currentSeg = segments[pageIdx] ?? null;
  const hasDocument = Boolean(fileName);

  const originalCard = (
    <Card className="p-0 overflow-hidden flex flex-col min-h-[420px]">
      <div className="px-4 py-2.5 border-b border-[var(--border-subtle)] bg-slate-500/5 text-xs font-bold flex items-center justify-between">
        <span>{t.pdf.originalPane}</span>
        <div className="flex items-center gap-1.5">
          {fileType && <Badge variant="neutral">{fileType.toUpperCase()}</Badge>}
          <Badge variant="neutral">LTR</Badge>
        </div>
      </div>
      {fileType === 'pdf' && pdfUrl ? (
        <iframe
          key={`${pdfUrl}-${zoom}`}
          src={`${pdfUrl}#zoom=${zoom}`}
          title={fileName}
          className="w-full flex-1 min-h-[460px] bg-white border-0"
        />
      ) : currentSeg ? (
        <div
          ref={leftRef}
          onScroll={() => handleSyncScroll('left')}
          className="p-5 flex-1 overflow-y-auto"
        >
          <FormattedDocumentBlock
            text={currentSeg.original}
            dir="ltr"
            fontSizePx={(zoom / 100) * 14}
          />
        </div>
      ) : (
        <div className="flex-1 flex items-center justify-center p-6 text-xs text-[var(--text-muted)]">
          {language === 'ar' ? 'لا يوجد محتوى أصلي محمّل' : 'No original document loaded'}
        </div>
      )}
    </Card>
  );

  const translatedCard = (
    <Card className="p-0 overflow-hidden flex flex-col min-h-[420px]">
      <div className="px-4 py-2.5 border-b border-[var(--border-subtle)] bg-slate-500/5 text-xs font-bold flex items-center justify-between">
        <span>{t.pdf.translatedPane}</span>
        <Badge variant="primary">RTL</Badge>
      </div>
      <div
        ref={rightRef}
        onScroll={() => handleSyncScroll('right')}
        className="p-5 flex-1 overflow-y-auto"
      >
        {currentSeg && currentSeg.translated ? (
          <FormattedDocumentBlock
            text={currentSeg.translated}
            dir={language === 'ar' ? 'rtl' : 'ltr'}
            fontSizePx={(zoom / 100) * 14}
          />
        ) : (
          <div className="space-y-3 text-xs text-[var(--text-muted)] leading-relaxed">
            <div className="flex items-center justify-between gap-2">
              <p className="font-semibold text-[var(--text-primary)]">
                {autoTranslating
                  ? language === 'ar'
                    ? `جارٍ ترجمة الصفحة ${pageIdx + 1} تلقائياً...`
                    : `Auto-translating page ${pageIdx + 1}...`
                  : language === 'ar'
                    ? 'لم تُترجم هذه الصفحة بعد.'
                    : 'This page has not been translated yet.'}
              </p>
              {currentSeg?.original?.trim() && !autoTranslating && (
                <Button
                  size="sm"
                  variant="outline"
                  onClick={() => void translatePagesSequentially(segments, pageIdx)}
                >
                  {language === 'ar' ? 'ترجمة الآن' : 'Translate Now'}
                </Button>
              )}
            </div>
            {currentSeg?.original?.trim() && (
              <div className="p-3 rounded-xl border border-[var(--border-subtle)] bg-slate-500/5 space-y-1.5">
                <div className="text-[10px] font-bold uppercase tracking-wider text-[var(--text-muted)]">
                  {language === 'ar' ? 'النص المستخرج (قبل الترجمة)' : 'Extracted Text'}
                </div>
                <FormattedDocumentBlock
                  text={currentSeg.original}
                  dir="ltr"
                  fontSizePx={Math.max(12, (zoom / 100) * 13)}
                />
              </div>
            )}
            {notice && (
              <div className="p-3 rounded-xl border border-[var(--brand-accent)]/35 bg-[var(--brand-accent)]/10 text-[var(--text-primary)]/85">
                {notice}
              </div>
            )}
          </div>
        )}
      </div>
    </Card>
  );

  return (
    <div className="space-y-4 h-full flex flex-col">
      <input
        ref={fileInputRef}
        type="file"
        accept=".pdf,.docx,.pptx,.txt,.md"
        className="hidden"
        onChange={handleBrowserFileChange}
      />

      <div>
        <h2 className="text-xl font-extrabold">{t.pdf.title}</h2>
        <p className="text-xs text-[var(--text-muted)] mt-0.5">{t.pdf.subtitle}</p>
      </div>

      {/* Toolbar */}
      <Card className="p-3 flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2 min-w-0">
          <FileText className="w-4 h-4 text-[var(--brand-primary)] shrink-0" />
          <span className="text-sm font-bold truncate max-w-[200px]">
            {fileName || (language === 'ar' ? 'لم يتم اختيار ملف' : 'No file selected')}
          </span>
          {isSample && <Badge variant="warning">{t.pdf.sampleNotice}</Badge>}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Button size="sm" variant="outline" loading={loading} onClick={handleOpenFile}>
            {loading ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <FileUp className="w-3.5 h-3.5" />}
            {t.pdf.openFile}
          </Button>

          {/* Swap Panes button */}
          <Button
            size="sm"
            variant="ghost"
            onClick={() => setSwapped((s) => !s)}
            title={language === 'ar' ? 'تبديل مكان الأصل والترجمة' : 'Swap Original & Translated panes'}
          >
            <ArrowLeftRight className="w-3.5 h-3.5" />
            <span className="hidden sm:inline">
              {language === 'ar' ? 'تبديل الجهتين' : 'Swap'}
            </span>
          </Button>

          {/* Page / Segment Navigation */}
          {segments.length > 1 && (
            <div className="flex items-center gap-1 px-2 py-1 rounded-xl border border-[var(--border-subtle)] text-xs font-semibold">
              <button
                type="button"
                disabled={pageIdx === 0}
                onClick={() => setPageIdx((p) => Math.max(0, p - 1))}
                className="p-0.5 disabled:opacity-30"
                aria-label={t.pdf.prevPage}
              >
                <ChevronRight className="w-4 h-4 rtl:rotate-0 ltr:rotate-180" />
              </button>
              <span className="px-1 tabular-nums">
                {t.pdf.pageOf} {pageIdx + 1} / {segments.length}
              </span>
              <button
                type="button"
                disabled={pageIdx >= segments.length - 1}
                onClick={() => setPageIdx((p) => Math.min(segments.length - 1, p + 1))}
                className="p-0.5 disabled:opacity-30"
                aria-label={t.pdf.nextPage}
              >
                <ChevronLeft className="w-4 h-4 rtl:rotate-0 ltr:rotate-180" />
              </button>
            </div>
          )}

          {/* Zoom */}
          <div className="flex items-center gap-1 px-2 py-1 rounded-xl border border-[var(--border-subtle)] text-xs font-semibold">
            <button
              type="button"
              onClick={() => setZoom((z) => Math.max(70, z - 10))}
              title={t.pdf.zoomOut}
            >
              <ZoomOut className="w-3.5 h-3.5" />
            </button>
            <span className="w-10 text-center tabular-nums">{zoom}%</span>
            <button
              type="button"
              onClick={() => setZoom((z) => Math.min(160, z + 10))}
              title={t.pdf.zoomIn}
            >
              <ZoomIn className="w-3.5 h-3.5" />
            </button>
          </div>

          {/* Synced Scroll toggle */}
          <div className="flex items-center gap-2 px-2.5 py-1 rounded-xl border border-[var(--border-subtle)]">
            <Link2 className="w-3.5 h-3.5 text-[var(--brand-primary)]" />
            <span className="text-xs font-semibold">{t.pdf.syncedScroll}</span>
            <Switch checked={syncedScroll} onChange={setSyncedScroll} />
          </div>

          {/* Export dropdown */}
          <div className="relative">
            <Button size="sm" onClick={() => setExportOpen((o) => !o)} disabled={!hasDocument}>
              <Download className="w-3.5 h-3.5" />
              {t.pdf.exportMenu}
            </Button>
            {exportOpen && (
              <div className="absolute end-0 mt-1.5 w-56 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xl p-1.5 z-30 space-y-0.5 text-xs">
                {(
                  [
                    ['bilingual', 'pdf', t.pdf.bilingualPdf],
                    ['bilingual', 'docx', t.pdf.bilingualDocx],
                    ['bilingual', 'md', t.pdf.bilingualMd],
                    ['translated_only', 'pdf', t.pdf.translatedPdf],
                    ['translated_only', 'docx', t.pdf.translatedDocx],
                    ['translated_only', 'md', t.pdf.translatedMd],
                  ] as const
                ).map(([mode, fmt, label]) => (
                  <button
                    key={`${mode}-${fmt}`}
                    type="button"
                    onClick={() => handleExport(mode, fmt)}
                    className="w-full text-start px-3 py-2 rounded-lg font-semibold hover:bg-slate-500/10 transition-colors"
                  >
                    {label}
                  </button>
                ))}
              </div>
            )}
          </div>
        </div>
      </Card>

      {translatingProgress && (
        <div className="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2 rounded-xl border border-[var(--brand-primary)]/30 bg-[var(--brand-primary)]/10 text-xs">
          <div className="flex items-center gap-2 font-semibold">
            {autoTranslating && <Loader2 className="w-3.5 h-3.5 animate-spin text-[var(--brand-primary)]" />}
            <span>
              {autoTranslating
                ? language === 'ar'
                  ? `جارٍ الترجمة التلقائية: ${translatingProgress.done} / ${translatingProgress.total} صفحة`
                  : `Auto-translating: ${translatingProgress.done} / ${translatingProgress.total} pages`
                : language === 'ar'
                  ? `اكتملت ترجمة ${translatingProgress.done} / ${translatingProgress.total} صفحة`
                  : `Translated ${translatingProgress.done} / ${translatingProgress.total} pages`}
            </span>
          </div>
          {autoTranslating ? (
            <button
              type="button"
              onClick={() => {
                cancelAutoRef.current = true;
              }}
              className="text-xs font-bold text-rose-600 dark:text-rose-400 hover:underline"
            >
              {language === 'ar' ? 'إيقاف مؤقت' : 'Pause'}
            </button>
          ) : (
            translatingProgress.done < translatingProgress.total && (
              <button
                type="button"
                onClick={() => void translatePagesSequentially(segments, pageIdx)}
                className="text-xs font-bold text-[var(--brand-primary)] hover:underline"
              >
                {language === 'ar' ? 'متابعة الترجمة' : 'Resume'}
              </button>
            )
          )}
        </div>
      )}

      {notice && hasDocument && (
        <div className="flex items-start gap-2.5 p-3 rounded-xl border border-[var(--brand-accent)]/30 bg-[var(--brand-accent)]/10 text-xs">
          <Info className="w-4 h-4 text-[var(--brand-accent)] shrink-0 mt-0.5" />
          <p className="leading-relaxed text-[var(--text-primary)]/90">{notice}</p>
        </div>
      )}

      {/* Side-by-side viewer or clean empty state */}
      {!hasDocument ? (
        <Card className="flex-1 min-h-[380px] flex flex-col items-center justify-center p-8 gap-4">
          <EmptyState
            icon={FileText}
            title={
              language === 'ar'
                ? 'افتح ملف PDF أو مستند للمعاينة المزدوجة'
                : 'Open a PDF or document for side-by-side preview'
            }
            description={
              language === 'ar'
                ? 'يدعم ملفات PDF (معاينة مرئية مدمجة)، DOCX، PPTX، TXT، وMD مع إمكانية تبديل الجهتين والتصدير.'
                : 'Supports PDF (built-in visual viewer), DOCX, PPTX, TXT, and MD with pane swapping and export.'
            }
          />
          <div className="flex flex-wrap items-center gap-2">
            <Button size="sm" onClick={handleOpenFile}>
              <FileUp className="w-3.5 h-3.5" />
              {t.pdf.openFile}
            </Button>
            <Button size="sm" variant="outline" onClick={handleLoadSample}>
              {language === 'ar' ? 'تحميل معاينة نموذجية' : 'Load sample preview'}
            </Button>
          </div>
        </Card>
      ) : (
        <div className={cn('grid grid-cols-1 lg:grid-cols-2 gap-4 flex-1 min-h-[420px]')}>
          {swapped ? (
            <>
              {translatedCard}
              {originalCard}
            </>
          ) : (
            <>
              {originalCard}
              {translatedCard}
            </>
          )}
        </div>
      )}
    </div>
  );
};
