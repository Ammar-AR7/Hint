import React, { useEffect, useRef, useState } from 'react';
import {
  ArrowLeftRight,
  ChevronLeft,
  ChevronRight,
  Download,
  Eye,
  FileText,
  FileUp,
  Info,
  Link2,
  Loader2,
  Square,
  Type,
  X,
  ZoomIn,
  ZoomOut,
} from 'lucide-react';
import { Badge, Button, Card, EmptyState, Switch, cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import {
  detectOppositeTargetLang,
  exportDocument,
  extractDocument,
  isTauriRuntime,
  readDocumentBytes,
  translateDocumentPage,
  type DocumentSegment,
} from '@/hooks/useHintIpc';

const SAMPLE_SEGMENTS: DocumentSegment[] = [
  {
    index: 1,
    original: `# Hint Desktop — Architecture Overview\n\n1. Zero-Bloat Native Core\nHint relies on Windows native OCR (\`Windows.Media.Ocr\`) and offline Piper Arabic TTS to keep the installer lightweight and responsive.\n\n2. Smart Model Routing\nWhen a local language model is installed, Hint routes short lookups to the instant SQLite FTS cache while reserving larger tiers for technical documents.\n\n3. Code Shield\n- Inline code snippets wrapped in backticks are preserved verbatim.\n- Fenced code blocks and URLs never lose syntax integrity.`,
    translated: `# تطبيق Hint لسطح المكتب — نظرة عامة على المعمارية\n\n1. نواة أصلية خفيفة بدون تضخم\nيعتمد Hint على محرك قراءة الصور الأصلي في Windows (\`Windows.Media.Ocr\`) ومحرك النطق العربي المحلي Piper للحفاظ على مثبّت خفيف واستجابة فورية.\n\n2. التوجيه الذكي للنماذج\nعند تثبيت نموذج لغوي محلي، يوجّه Hint عمليات البحث القصيرة إلى ذاكرة SQLite FTS الفورية بينما يخصص الطبقات الأكبر للمستندات التقنية.\n\n3. درع الكود (Code Shield)\n- تُحفظ المقاطع البرمجية المحاطة بـ backticks كما هي تماماً.\n- الكتل البرمجية والروابط تحتفظ بسلامة صياغتها بالكامل.`,
  },
  {
    index: 2,
    original: `## Multi-Domain Acronym Resolver\nTechnical and medical documents frequently contain ambiguous acronyms such as AI, OS, and PR. Hint groups meanings by domain so users immediately see the relevant translation.\n\n## Dual Export Options\n- Alternating full-page visual bilingual export.\n- Translated-only layout preserving original colors and slide structure.`,
    translated: `## محلّل الاختصارات متعدد المجالات\nتحتوي المستندات التقنية والطبية باستمرار على اختصارات متعددة المعاني مثل AI وOS وPR. يجمّع Hint المعاني حسب المجال ليصل المستخدم فوراً للترجمة الصحيحة.\n\n## خيارات التصدير المزدوج\n- تصدير متناوب صفحة أصلية تليها صفحة مترجمة بنفس التنسيق.\n- تصدير النسخة المترجمة فقط مع حفظ الألوان وتقسيم السلايدات.`,
  },
];

function isArabicText(text: string): boolean {
  let ar = 0;
  let en = 0;
  for (const ch of text.slice(0, 600)) {
    const c = ch.charCodeAt(0);
    if (c >= 0x0600 && c <= 0x06ff) ar += 1;
    else if ((c >= 65 && c <= 90) || (c >= 97 && c <= 122)) en += 1;
  }
  return ar >= en && ar > 0;
}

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
      i += 1;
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
  const { language, arabicFont, englishFont, pushToast } = useAppStore();
  const t = getTranslations(language);

  const [fileName, setFileName] = useState<string>('');
  const [fileType, setFileType] = useState<string>('');
  const [pdfUrl, setPdfUrl] = useState<string | null>(null);
  const [segments, setSegments] = useState<DocumentSegment[]>([]);
  const [targetLang, setTargetLang] = useState<'ar' | 'en'>('ar');
  const [notice, setNotice] = useState<string | null>(null);
  const [isSample, setIsSample] = useState(false);
  const [loading, setLoading] = useState(false);
  const [autoTranslating, setAutoTranslating] = useState(false);
  const [translatingProgress, setTranslatingProgress] = useState<{ done: number; total: number } | null>(null);
  const [viewMode, setViewMode] = useState<'visual' | 'text'>('visual');
  const [exportFont, setExportFont] = useState<string>(arabicFont || 'Noto Sans Arabic');
  const [exportFontScale, setExportFontScale] = useState<number>(100);
  const cancelAutoRef = useRef(false);
  const jobIdRef = useRef(0);

  const [pageIdx, setPageIdx] = useState(0);
  const [zoom, setZoom] = useState(100);
  const [syncedScroll, setSyncedScroll] = useState(true);
  const [swapped, setSwapped] = useState(false);
  const [exportOpen, setExportOpen] = useState(false);

  const fileInputRef = useRef<HTMLInputElement>(null);
  const origScrollRef = useRef<HTMLDivElement>(null);
  const trScrollRef = useRef<HTMLDivElement>(null);
  const origPageRefs = useRef<Record<number, HTMLDivElement | null>>({});
  const trPageRefs = useRef<Record<number, HTMLDivElement | null>>({});
  const syncingRef = useRef(false);

  useEffect(() => {
    return () => {
      if (pdfUrl) URL.revokeObjectURL(pdfUrl);
    };
  }, [pdfUrl]);

  // Live DOM auto-fitter for overlaid visual translation blocks so text never clips or overlaps
  useEffect(() => {
    const runFit = () => {
      const scale = exportFontScale / 100;
      const nodes = document.querySelectorAll<HTMLElement>('.hint-live-tr-block');
      nodes.forEach((el) => {
        const parent = el.parentElement;
        if (!parent) return;
        const pw = parent.clientWidth || 640;
        const baseCqw = parseFloat(el.getAttribute('data-base-cqw') || '1.15');
        let px = Math.max(7.5, ((baseCqw * pw) / 100) * scale);
        el.style.fontSize = `${px.toFixed(2)}px`;
        let guard = 0;
        while (
          guard < 36 &&
          px > 7 &&
          (el.scrollHeight > el.clientHeight + 1.5 || el.scrollWidth > el.clientWidth + 1.5)
        ) {
          px -= 0.45;
          el.style.fontSize = `${px.toFixed(2)}px`;
          guard += 1;
        }
      });
    };
    const raf = requestAnimationFrame(runFit);
    window.addEventListener('resize', runFit);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener('resize', runFit);
    };
  }, [segments, zoom, viewMode, exportFont, exportFontScale, swapped]);

  const replacePdfUrl = (next: string | null) => {
    setPdfUrl((prev) => {
      if (prev) URL.revokeObjectURL(prev);
      return next;
    });
  };

  const hasVisualPages = segments.some((s) => Boolean(s.page_image_base64));
  const useVisual = viewMode === 'visual' && hasVisualPages;
  const origDocIsAr = segments.length > 0 ? isArabicText(segments[0].original || '') : false;
  const trDocIsAr = targetLang === 'ar';

  const handleClearFile = () => {
    cancelAutoRef.current = true;
    jobIdRef.current += 1;
    replacePdfUrl(null);
    setFileName('');
    setFileType('');
    setSegments([]);
    setNotice(null);
    setIsSample(false);
    setAutoTranslating(false);
    setTranslatingProgress(null);
    setPageIdx(0);
  };

  const handleLoadSample = () => {
    replacePdfUrl(null);
    setFileName('Hint_Architecture_Sample.md');
    setFileType('md');
    setSegments(SAMPLE_SEGMENTS);
    setTargetLang('ar');
    setPageIdx(0);
    setIsSample(true);
    setViewMode('text');
    setNotice(
      language === 'ar'
        ? 'تم تحميل معاينة نموذجية توضيحية. يمكنك فتح ملف PDF أو DOCX أو PPTX أو TXT أو MD حقيقي من جهازك.'
        : 'Loaded illustrative sample preview. Open a real PDF, DOCX, PPTX, TXT, or MD file from your device.'
    );
  };

  const translatePagesSequentially = async (
    initial: DocumentSegment[],
    resolvedTarget: 'ar' | 'en',
    startIdx = 0
  ) => {
    const jobId = ++jobIdRef.current;
    cancelAutoRef.current = false;
    setAutoTranslating(true);
    const total = initial.length;
    let done = initial.filter((s) => s.translated.trim().length > 0).length;
    setTranslatingProgress({ done, total });

    const order: number[] = [];
    if (startIdx >= 0 && startIdx < total) order.push(startIdx);
    for (let i = 0; i < total; i++) {
      if (i !== startIdx) order.push(i);
    }

    const work = initial.map((s) => ({ ...s }));

    for (const idx of order) {
      if (cancelAutoRef.current || jobIdRef.current !== jobId) break;
      const seg = work[idx];
      if (!seg.original.trim() || seg.translated.trim()) continue;
      try {
        const updated = await translateDocumentPage(seg, resolvedTarget);
        if (cancelAutoRef.current || jobIdRef.current !== jobId) break;
        work[idx] = updated;
        setSegments([...work]);
        done += 1;
        setTranslatingProgress({ done, total });
      } catch {
        // continue cleanly to next page
      }
    }
    if (jobIdRef.current === jobId) {
      setAutoTranslating(false);
    }
  };

  const loadLocalPath = async (path: string) => {
    cancelAutoRef.current = true;
    jobIdRef.current += 1;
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
      const oppTarget = detectOppositeTargetLang(extracted);
      setTargetLang(oppTarget);
      setSegments(extracted);
      setNotice(preview?.notice ?? null);
      if (extracted.some((s) => Boolean(s.page_image_base64))) {
        setViewMode('visual');
      } else {
        setViewMode('text');
      }
      pushToast(name, 'success');

      if (extracted.some((s) => s.original.trim().length > 0)) {
        setLoading(false);
        void translatePagesSequentially(extracted, oppTarget, 0);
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
        setTargetLang('ar');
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
        const segs = parts.map((p, i) => ({
          index: i + 1,
          original: p,
          translated: '',
        }));
        setSegments(segs);
        setTargetLang(detectOppositeTargetLang(segs));
        setViewMode('text');
      }
      pushToast(f.name, 'success');
    } catch (err) {
      pushToast(String(err), 'error');
    } finally {
      setLoading(false);
    }
  };

  const handleSyncScroll = (source: 'orig' | 'tr') => {
    if (!syncedScroll || syncingRef.current) return;
    const from = source === 'orig' ? origScrollRef.current : trScrollRef.current;
    const to = source === 'orig' ? trScrollRef.current : origScrollRef.current;
    if (!from || !to) return;
    syncingRef.current = true;
    const ratio = from.scrollTop / Math.max(1, from.scrollHeight - from.clientHeight);
    to.scrollTop = ratio * Math.max(1, to.scrollHeight - to.clientHeight);
    requestAnimationFrame(() => {
      syncingRef.current = false;
    });
  };

  const jumpToPage = (nextIdx: number) => {
    const clamped = Math.max(0, Math.min(segments.length - 1, nextIdx));
    setPageIdx(clamped);
    origPageRefs.current[clamped]?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    trPageRefs.current[clamped]?.scrollIntoView({ behavior: 'smooth', block: 'start' });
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
    const out = await exportDocument(fileName, { mode, format }, segments, {
      arabicFont: exportFont,
      englishFont,
      fontScalePct: exportFontScale,
    });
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

  const hasDocument = Boolean(fileName);
  const scaleFactor = zoom / 100;

  const originalCard = (
    <Card className="p-0 overflow-hidden flex flex-col max-h-[72vh] min-h-[460px]">
      <div className="px-4 py-2.5 border-b border-[var(--border-subtle)] bg-slate-500/5 text-xs font-bold flex items-center justify-between shrink-0">
        <span>{t.pdf.originalPane}</span>
        <div className="flex items-center gap-1.5">
          {fileType && <Badge variant="neutral">{fileType.toUpperCase()}</Badge>}
          <Badge variant="neutral">{origDocIsAr ? 'RTL' : 'LTR'}</Badge>
        </div>
      </div>

      {useVisual ? (
        <div
          ref={origScrollRef}
          onScroll={() => handleSyncScroll('orig')}
          className="flex-1 overflow-auto p-3 space-y-4 bg-slate-500/5"
        >
          {segments.map((seg, idx) => {
            const aspect =
              seg.page_width && seg.page_height
                ? `${seg.page_width} / ${seg.page_height}`
                : '16 / 9';
            return (
              <div
                key={`orig-${seg.index}`}
                ref={(el) => {
                  origPageRefs.current[idx] = el;
                }}
                style={{ width: `${Math.max(100, scaleFactor * 100)}%` }}
                className="mx-auto space-y-1.5"
              >
                <div className="flex items-center justify-between px-1 text-[10px] font-bold text-[var(--text-muted)]">
                  <span>
                    {language === 'ar' ? `صفحة / سلايد ${seg.index}` : `Page / Slide ${seg.index}`}
                  </span>
                </div>
                {seg.page_image_base64 ? (
                  <div
                    className="relative w-full rounded-lg border border-[var(--border-subtle)] bg-white shadow-sm overflow-hidden"
                    style={{ aspectRatio: aspect }}
                  >
                    <img
                      src={`data:image/png;base64,${seg.page_image_base64}`}
                      alt={`Original page ${seg.index}`}
                      className="w-full h-full object-contain block pointer-events-none select-none"
                    />
                    {/* Transparent selectable text overlay matching source coordinates */}
                    {(seg.layout_blocks ?? []).map((b) => (
                      <div
                        key={`orig-b-${seg.index}-${b.id}`}
                        dir={isArabicText(b.original) ? 'rtl' : 'ltr'}
                        style={{
                          left: `${b.x_pct}%`,
                          top: `${b.y_pct}%`,
                          width: `${b.w_pct}%`,
                          height: `${b.h_pct}%`,
                          fontSize: `${Math.max(9, b.font_scale * 11)}px`,
                        }}
                        className="absolute text-transparent selection:bg-sky-400/35 selection:text-transparent leading-tight overflow-hidden select-text cursor-text"
                      >
                        {b.original}
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                    <FormattedDocumentBlock
                      text={seg.original}
                      dir={isArabicText(seg.original) ? 'rtl' : 'ltr'}
                      fontSizePx={scaleFactor * 14}
                    />
                  </div>
                )}
              </div>
            );
          })}
        </div>
      ) : fileType === 'pdf' && pdfUrl ? (
        <iframe
          key={`${pdfUrl}-${zoom}`}
          src={`${pdfUrl}#zoom=${zoom}`}
          title={fileName}
          className="w-full flex-1 min-h-[460px] bg-white border-0"
        />
      ) : (
        <div
          ref={origScrollRef}
          onScroll={() => handleSyncScroll('orig')}
          className="p-4 flex-1 overflow-y-auto space-y-5"
        >
          {segments.map((seg, idx) => (
            <div
              key={`orig-txt-${seg.index}`}
              ref={(el) => {
                origPageRefs.current[idx] = el;
              }}
              className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 space-y-2"
            >
              <Badge variant="neutral">
                {language === 'ar' ? `صفحة ${seg.index}` : `Page ${seg.index}`}
              </Badge>
              <FormattedDocumentBlock
                text={seg.original}
                dir={isArabicText(seg.original) ? 'rtl' : 'ltr'}
                fontSizePx={scaleFactor * 14}
              />
            </div>
          ))}
        </div>
      )}
    </Card>
  );

  const translatedCard = (
    <Card className="p-0 overflow-hidden flex flex-col max-h-[72vh] min-h-[460px]">
      <div className="px-4 py-2.5 border-b border-[var(--border-subtle)] bg-slate-500/5 text-xs font-bold flex items-center justify-between shrink-0">
        <span>
          {trDocIsAr
            ? language === 'ar'
              ? 'الترجمة العربية'
              : 'Arabic Translation'
            : language === 'ar'
              ? 'الترجمة الإنجليزية'
              : 'English Translation'}
        </span>
        <Badge variant="primary">{trDocIsAr ? 'RTL' : 'LTR'}</Badge>
      </div>

      <div
        ref={trScrollRef}
        onScroll={() => handleSyncScroll('tr')}
        className="flex-1 overflow-auto p-3 space-y-4 bg-slate-500/5"
      >
        {segments.map((seg, idx) => {
          const aspect =
            seg.page_width && seg.page_height
              ? `${seg.page_width} / ${seg.page_height}`
              : '16 / 9';
          const blocks = seg.layout_blocks ?? [];
          const hasVisualOverlay = useVisual && Boolean(seg.page_image_base64) && blocks.length > 0;

          return (
            <div
              key={`tr-${seg.index}`}
              ref={(el) => {
                trPageRefs.current[idx] = el;
              }}
              style={{ width: `${Math.max(100, scaleFactor * 100)}%` }}
              className="mx-auto space-y-1.5"
            >
              <div className="flex items-center justify-between px-1 text-[10px] font-bold text-[var(--text-muted)]">
                <span>
                  {trDocIsAr
                    ? `صفحة / سلايد ${seg.index} (مترجم)`
                    : `Page / Slide ${seg.index} (Translated)`}
                </span>
                {!seg.translated && autoTranslating && (
                  <span className="inline-flex items-center gap-1 text-[var(--brand-primary)]">
                    <Loader2 className="w-3 h-3 animate-spin" />
                    {language === 'ar' ? 'جارٍ الترجمة...' : 'Translating...'}
                  </span>
                )}
              </div>

              {hasVisualOverlay ? (
                <div
                  className="relative w-full rounded-lg border border-[var(--border-subtle)] bg-white shadow-sm overflow-hidden"
                  style={{ aspectRatio: aspect, containerType: 'inline-size' }}
                >
                  <img
                    src={`data:image/png;base64,${seg.page_image_base64}`}
                    alt={`Translated page ${seg.index}`}
                    className="w-full h-full object-contain block pointer-events-none select-none"
                  />
                  {blocks.map((b) => {
                    const txt = b.translated?.trim() || b.original;
                    const bRtl = isArabicText(txt);
                    const fsCqw = Math.min(2.3, Math.max(0.82, b.font_scale * 1.15));
                    return (
                      <div
                        key={`tr-b-${seg.index}-${b.id}`}
                        dir={bRtl ? 'rtl' : 'ltr'}
                        data-base-cqw={fsCqw.toFixed(2)}
                        style={{
                          left: `${b.x_pct}%`,
                          top: `${b.y_pct}%`,
                          width: `${b.w_pct}%`,
                          height: `${b.h_pct}%`,
                          backgroundColor: b.bg_hex || '#FFFFFF',
                          color: b.text_hex || '#111827',
                          fontFamily: bRtl
                            ? `'${exportFont}', 'Noto Sans Arabic', sans-serif`
                            : `'${englishFont}', 'IBM Plex Sans Arabic', sans-serif`,
                          fontWeight: b.is_bold || b.is_heading ? 700 : 400,
                          fontStyle: b.is_italic ? 'italic' : 'normal',
                          textAlign: bRtl ? 'right' : 'left',
                          whiteSpace: 'pre-line',
                          fontSize: `${(fsCqw * (exportFontScale / 100)).toFixed(2)}cqw`,
                          opacity: b.translated?.trim() ? 1 : 0.72,
                        }}
                        className="hint-live-tr-block absolute rounded-[3px] px-1 py-0.5 leading-snug overflow-hidden break-words select-text flex flex-col justify-start"
                        title={b.original}
                      >
                        {txt}
                      </div>
                    );
                  })}
                </div>
              ) : (
                <div className="rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                  {seg.translated ? (
                    <FormattedDocumentBlock
                      text={seg.translated}
                      dir={trDocIsAr ? 'rtl' : 'ltr'}
                      fontSizePx={scaleFactor * 14 * (exportFontScale / 100)}
                    />
                  ) : (
                    <div className="flex items-center justify-between gap-2 text-xs text-[var(--text-muted)]">
                      <span>
                        {autoTranslating
                          ? language === 'ar'
                            ? `بانتظار ترجمة الصفحة ${seg.index}...`
                            : `Waiting to translate page ${seg.index}...`
                          : language === 'ar'
                            ? 'لم تُترجم هذه الصفحة بعد.'
                            : 'Not translated yet.'}
                      </span>
                      {seg.original.trim() && !autoTranslating && (
                        <Button
                          size="sm"
                          variant="outline"
                          onClick={() => void translatePagesSequentially(segments, targetLang, idx)}
                        >
                          {language === 'ar' ? 'ترجمة الآن' : 'Translate'}
                        </Button>
                      )}
                    </div>
                  )}
                </div>
              )}
            </div>
          );
        })}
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
          <span className="text-sm font-bold truncate max-w-[180px]">
            {fileName || (language === 'ar' ? 'لم يتم اختيار ملف' : 'No file selected')}
          </span>
          {isSample && <Badge variant="warning">{t.pdf.sampleNotice}</Badge>}
          {hasDocument && (
            <Button
              size="sm"
              variant="ghost"
              onClick={handleClearFile}
              title={language === 'ar' ? 'إغلاق / تغيير الملف' : 'Close / change file'}
              className="px-2 text-[var(--text-muted)] hover:text-rose-500"
            >
              <X className="w-3.5 h-3.5" />
            </Button>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <Button size="sm" variant="outline" loading={loading} onClick={handleOpenFile}>
            {loading ? <Loader2 className="w-3.5 h-3.5 animate-spin" /> : <FileUp className="w-3.5 h-3.5" />}
            {t.pdf.openFile}
          </Button>

          {hasVisualPages && (
            <div className="inline-flex rounded-xl border border-[var(--border-subtle)] p-0.5 text-[11px] font-semibold">
              <button
                type="button"
                onClick={() => setViewMode('visual')}
                className={cn(
                  'inline-flex items-center gap-1 px-2.5 py-1 rounded-lg transition-colors',
                  viewMode === 'visual'
                    ? 'bg-[var(--brand-primary)] text-[var(--color-primary-foreground)]'
                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                )}
              >
                <Eye className="w-3 h-3" />
                {language === 'ar' ? 'بنفس التنسيق' : 'Visual'}
              </button>
              <button
                type="button"
                onClick={() => setViewMode('text')}
                className={cn(
                  'inline-flex items-center gap-1 px-2.5 py-1 rounded-lg transition-colors',
                  viewMode === 'text'
                    ? 'bg-[var(--brand-primary)] text-[var(--color-primary-foreground)]'
                    : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
                )}
              >
                <Type className="w-3 h-3" />
                {language === 'ar' ? 'نصي' : 'Text'}
              </button>
            </div>
          )}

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

          {segments.length > 1 && (
            <div className="flex items-center gap-1 px-2 py-1 rounded-xl border border-[var(--border-subtle)] text-xs font-semibold">
              <button
                type="button"
                disabled={pageIdx === 0}
                onClick={() => jumpToPage(pageIdx - 1)}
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
                onClick={() => jumpToPage(pageIdx + 1)}
                className="p-0.5 disabled:opacity-30"
                aria-label={t.pdf.nextPage}
              >
                <ChevronLeft className="w-4 h-4 rtl:rotate-0 ltr:rotate-180" />
              </button>
            </div>
          )}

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
              onClick={() => setZoom((z) => Math.min(180, z + 10))}
              title={t.pdf.zoomIn}
            >
              <ZoomIn className="w-3.5 h-3.5" />
            </button>
          </div>

          <div className="flex items-center gap-2 px-2.5 py-1 rounded-xl border border-[var(--border-subtle)]">
            <Link2 className="w-3.5 h-3.5 text-[var(--brand-primary)]" />
            <span className="text-xs font-semibold">{t.pdf.syncedScroll}</span>
            <Switch checked={syncedScroll} onChange={setSyncedScroll} />
          </div>

          <select
            value={exportFont}
            onChange={(e) => setExportFont(e.target.value)}
            title={language === 'ar' ? 'خط الترجمة والتصدير' : 'Translation & export font'}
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
            value={exportFontScale}
            onChange={(e) => setExportFontScale(Number(e.target.value))}
            title={language === 'ar' ? 'حجم خط الترجمة' : 'Translation font size'}
            className="h-8 px-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-xs font-semibold tabular-nums focus:outline-none focus:ring-2 focus:ring-[var(--brand-primary)]/30"
          >
            <option value={85}>85%</option>
            <option value={100}>100%</option>
            <option value={115}>115%</option>
            <option value={125}>125%</option>
          </select>

          <div className="relative">
            <Button size="sm" onClick={() => setExportOpen((o) => !o)} disabled={!hasDocument}>
              <Download className="w-3.5 h-3.5" />
              {t.pdf.exportMenu}
            </Button>
            {exportOpen && (
              <div className="absolute end-0 mt-1.5 w-60 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xl p-1.5 z-30 space-y-0.5 text-xs">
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
                  ? `جارٍ الترجمة التلقائية (${targetLang === 'ar' ? 'إلى العربية' : 'إلى الإنجليزية'}): ${translatingProgress.done} / ${translatingProgress.total} صفحة`
                  : `Auto-translating (${targetLang.toUpperCase()}): ${translatingProgress.done} / ${translatingProgress.total} pages`
                : language === 'ar'
                  ? `اكتملت ترجمة ${translatingProgress.done} / ${translatingProgress.total} صفحة`
                  : `Translated ${translatingProgress.done} / ${translatingProgress.total} pages`}
            </span>
          </div>
          <div className="flex items-center gap-3">
            {autoTranslating ? (
              <button
                type="button"
                onClick={() => {
                  cancelAutoRef.current = true;
                  setAutoTranslating(false);
                }}
                className="inline-flex items-center gap-1 text-xs font-bold text-rose-600 dark:text-rose-400 hover:underline"
              >
                <Square className="w-3 h-3 fill-current" />
                {language === 'ar' ? 'إيقاف الترجمة' : 'Stop'}
              </button>
            ) : (
              translatingProgress.done < translatingProgress.total && (
                <button
                  type="button"
                  onClick={() => void translatePagesSequentially(segments, targetLang, pageIdx)}
                  className="text-xs font-bold text-[var(--brand-primary)] hover:underline"
                >
                  {language === 'ar' ? 'متابعة الترجمة' : 'Resume'}
                </button>
              )
            )}
          </div>
        </div>
      )}

      {notice && hasDocument && (
        <div className="flex items-start gap-2.5 p-3 rounded-xl border border-[var(--brand-accent)]/30 bg-[var(--brand-accent)]/10 text-xs">
          <Info className="w-4 h-4 text-[var(--brand-accent)] shrink-0 mt-0.5" />
          <p className="leading-relaxed text-[var(--text-primary)]/90">{notice}</p>
        </div>
      )}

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
                ? 'يدعم ملفات PDF (معاينة مطابقة للأصل بألوانه وتنسيقه وسلايداته)، DOCX، PPTX، TXT، وMD مع التصدير المتناوب.'
                : 'Supports PDF (visual layout-preserving side-by-side preview), DOCX, PPTX, TXT, and MD with alternating export.'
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
        <div className={cn('grid grid-cols-1 lg:grid-cols-2 gap-4 flex-1 min-h-[460px]')}>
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
