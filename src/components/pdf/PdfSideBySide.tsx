import React, { useRef, useState } from 'react';
import {
  ChevronLeft,
  ChevronRight,
  Download,
  FileText,
  Link2,
  ZoomIn,
  ZoomOut,
} from 'lucide-react';
import { Badge, Button, Card, Switch } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import { exportDocument } from '@/hooks/useHintIpc';
import type { DocumentPage } from '@/types';

const SAMPLE_PAGES: DocumentPage[] = [
  {
    pageNumber: 1,
    originalText: `Hint Desktop — Architecture Overview\n\n1. Zero-Bloat Native Core\nHint relies on Windows native OCR (Windows.Media.Ocr) and Speech Synthesis (Windows.Media.SpeechSynthesis) to keep the installer lightweight and responsive.\n\n2. Smart Model Routing\nWhen a local language model is installed, Hint routes short lookups to the instant SQLite FTS cache while reserving larger tiers for technical documents.\n\n3. Code Shield\nInline code snippets wrapped in backticks, fenced code blocks, and URLs are preserved verbatim during translation so developers never lose syntax integrity.`,
    translatedText: `تطبيق Hint لسطح المكتب — نظرة عامة على المعمارية\n\n1. نواة أصلية خفيفة بدون تضخم\nيعتمد Hint على محرك قراءة الصور الأصلي في Windows ومحرك النطق الأصلي للحفاظ على حجم مثبّت خفيف واستجابة فورية.\n\n2. التوجيه الذكي للنماذج\nعند تثبيت نموذج لغوي محلي، يوجّه Hint عمليات البحث القصيرة إلى ذاكرة SQLite FTS الفورية بينما يخصص الطبقات الأكبر للمستندات التقنية.\n\n3. درع الكود (Code Shield)\nتُحفظ المقاطع البرمجية المحاطة بـ backticks والكتل البرمجية والروابط كما هي تماماً أثناء الترجمة حتى لا يفقد المطور سلامة الصياغة.`,
  },
  {
    pageNumber: 2,
    originalText: `4. Multi-Domain Acronym Resolver\nTechnical and medical documents frequently contain ambiguous acronyms such as AI, OS, and PR. Hint groups meanings by domain so users immediately see the relevant translation.\n\n5. Dual Export Options\nEvery translated document can be exported in two clean modes:\n- Bilingual side-by-side layout for review and study.\n- Translated-only layout ready for distribution in Arabic RTL.`,
    translatedText: `4. محلّل الاختصارات متعدد المجالات\nتحتوي المستندات التقنية والطبية باستمرار على اختصارات متعددة المعاني مثل AI وOS وPR. يجمّع Hint المعاني حسب المجال ليصل المستخدم فوراً للترجمة الصحيحة.\n\n5. خيارات التصدير المزدوج\nيمكن تصدير كل مستند مترجم بوضعين واضحين:\n- وضع ثنائي اللغة للمراجعة والدراسة.\n- وضع النص المترجم فقط جاهزاً للنشر بالاتجاه العربي RTL.`,
  },
];

export const PdfSideBySide: React.FC = () => {
  const { language, pushToast } = useAppStore();
  const t = getTranslations(language);

  const [fileName, setFileName] = useState('Hint_Architecture_Sample.pdf');
  const [pageIdx, setPageIdx] = useState(0);
  const [zoom, setZoom] = useState(100);
  const [syncedScroll, setSyncedScroll] = useState(true);
  const [exportOpen, setExportOpen] = useState(false);

  const leftRef = useRef<HTMLDivElement>(null);
  const rightRef = useRef<HTMLDivElement>(null);
  const syncingRef = useRef(false);

  const currentPage = SAMPLE_PAGES[pageIdx];

  const handleSyncScroll = (source: 'left' | 'right') => {
    if (!syncedScroll || syncingRef.current) return;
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

  const handleExport = async (mode: 'bilingual' | 'translated_only', format: 'pdf' | 'docx' | 'md') => {
    setExportOpen(false);
    const out = await exportDocument(fileName.replace(/\.[^.]+$/, ''), { mode, format });
    if (out) pushToast(out, 'success');
  };

  return (
    <div className="space-y-4 h-full flex flex-col">
      <div>
        <h2 className="text-xl font-extrabold">{t.pdf.title}</h2>
        <p className="text-xs text-[var(--muted-text,#52606D)] mt-0.5">
          {t.pdf.subtitle}
        </p>
      </div>

      {/* Toolbar */}
      <Card className="p-3 flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-2 min-w-0">
          <FileText className="w-4 h-4 text-[var(--primary-color,#2B4C6F)] shrink-0" />
          <span className="text-sm font-bold truncate max-w-[200px]">{fileName}</span>
          <Badge variant="neutral">{t.pdf.sampleNotice}</Badge>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <label className="cursor-pointer">
            <input
              type="file"
              accept=".pdf,.docx,.pptx,.txt,.md"
              className="hidden"
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) {
                  setFileName(f.name);
                  pushToast(f.name, 'info');
                }
              }}
            />
            <span className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-xl border border-[var(--surface-border,#E5E0D5)] text-xs font-semibold hover:bg-slate-500/10">
              {t.pdf.openFile}
            </span>
          </label>

          {/* Page Navigation */}
          <div className="flex items-center gap-1 px-2 py-1 rounded-xl border border-[var(--surface-border,#E5E0D5)] text-xs font-semibold">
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
              {t.pdf.pageOf} {pageIdx + 1} / {SAMPLE_PAGES.length}
            </span>
            <button
              type="button"
              disabled={pageIdx >= SAMPLE_PAGES.length - 1}
              onClick={() => setPageIdx((p) => Math.min(SAMPLE_PAGES.length - 1, p + 1))}
              className="p-0.5 disabled:opacity-30"
              aria-label={t.pdf.nextPage}
            >
              <ChevronLeft className="w-4 h-4 rtl:rotate-0 ltr:rotate-180" />
            </button>
          </div>

          {/* Zoom */}
          <div className="flex items-center gap-1 px-2 py-1 rounded-xl border border-[var(--surface-border,#E5E0D5)] text-xs font-semibold">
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
          <div className="flex items-center gap-2 px-2.5 py-1 rounded-xl border border-[var(--surface-border,#E5E0D5)]">
            <Link2 className="w-3.5 h-3.5 text-[var(--primary-color,#2B4C6F)]" />
            <span className="text-xs font-semibold">{t.pdf.syncedScroll}</span>
            <Switch checked={syncedScroll} onChange={setSyncedScroll} />
          </div>

          {/* Export dropdown */}
          <div className="relative">
            <Button size="sm" onClick={() => setExportOpen((o) => !o)}>
              <Download className="w-3.5 h-3.5" />
              {t.pdf.exportMenu}
            </Button>
            {exportOpen && (
              <div className="absolute end-0 mt-1.5 w-52 rounded-xl border border-[var(--surface-border,#E5E0D5)] bg-[var(--surface-card,#FFFFFF)] shadow-xl p-1.5 z-30 space-y-0.5 text-xs">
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

      {/* Side-by-side panes */}
      <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 flex-1 min-h-[380px]">
        <Card className="p-0 overflow-hidden flex flex-col">
          <div className="px-4 py-2.5 border-b border-[var(--surface-border,#E5E0D5)] bg-slate-500/5 text-xs font-bold flex items-center justify-between">
            <span>{t.pdf.originalPane}</span>
            <Badge variant="neutral">LTR</Badge>
          </div>
          <div
            ref={leftRef}
            onScroll={() => handleSyncScroll('left')}
            dir="ltr"
            style={{ fontSize: `${(zoom / 100) * 14}px` }}
            className="p-5 flex-1 overflow-y-auto whitespace-pre-wrap leading-relaxed select-text"
          >
            {currentPage.originalText}
          </div>
        </Card>

        <Card className="p-0 overflow-hidden flex flex-col">
          <div className="px-4 py-2.5 border-b border-[var(--surface-border,#E5E0D5)] bg-slate-500/5 text-xs font-bold flex items-center justify-between">
            <span>{t.pdf.translatedPane}</span>
            <Badge variant="primary">RTL</Badge>
          </div>
          <div
            ref={rightRef}
            onScroll={() => handleSyncScroll('right')}
            dir="rtl"
            style={{ fontSize: `${(zoom / 100) * 14}px` }}
            className="p-5 flex-1 overflow-y-auto whitespace-pre-wrap leading-relaxed select-text"
          >
            {currentPage.translatedText}
          </div>
        </Card>
      </div>
    </div>
  );
};
