import React, { useEffect, useState } from 'react';
import {
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  Cloud,
  Cpu,
  Download,
  FolderInput,
  Info,
  Package,
  Sparkles,
  Upload,
} from 'lucide-react';
import { Badge, Button, Card, Input, Switch, cn } from '@/shared/ui';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import { MOCK_MODELS, listModels, setActiveModel } from '@/hooks/useHintIpc';
import type { ModelTierInfo } from '@/types';

export const ModelManager: React.FC = () => {
  const {
    language,
    smartRouting,
    cloudApiKey,
    cloudEndpoint,
    setSmartRouting,
    setActiveModelId,
    setActiveModelTier,
    setCloudConfig,
    pushToast,
  } = useAppStore();
  const t = getTranslations(language);

  const [models, setModels] = useState<ModelTierInfo[]>(MOCK_MODELS);
  const [cloudOpen, setCloudOpen] = useState(false);
  const [isDragging, setIsDragging] = useState(false);

  useEffect(() => {
    listModels().then((list) => {
      if (list && list.length > 0) {
        setModels(list);
        const active = list.find((m) => m.status === 'active');
        if (active) {
          setActiveModelId(active.id);
          setActiveModelTier(language === 'ar' ? active.nameAr : active.nameEn);
        }
      }
    });
  }, [setActiveModelId, setActiveModelTier, language]);

  const statusBadge = (status: ModelTierInfo['status']) => {
    if (status === 'active') {
      return <Badge variant="success">{t.models.statusActive}</Badge>;
    }
    if (status === 'downloaded') {
      return <Badge variant="primary">{t.models.statusDownloaded}</Badge>;
    }
    return <Badge variant="warning">{t.models.statusNotDownloaded}</Badge>;
  };

  const handleImportPackage = (fileName?: string) => {
    pushToast(
      fileName
        ? `${t.models.readyForImport}: ${fileName}`
        : t.models.downloadLaterNote,
      'info'
    );
  };

  const handleActivate = async (tierId: ModelTierInfo['id']) => {
    const ok = await setActiveModel(tierId);
    if (ok) {
      const picked = models.find((m) => m.id === tierId);
      setModels((prev) =>
        prev.map((m) => ({
          ...m,
          status:
            m.id === tierId
              ? 'active'
              : m.status === 'active'
                ? 'downloaded'
                : m.status,
        }))
      );
      if (picked) {
        setActiveModelId(picked.id);
        setActiveModelTier(language === 'ar' ? picked.nameAr : picked.nameEn);
      }
      pushToast(
        language === 'ar' ? `تم تفعيل النموذج: ${picked?.nameAr ?? tierId}` : `Activated model: ${picked?.nameEn ?? tierId}`,
        'success'
      );
    }
  };

  return (
    <div className="space-y-4">
      <div>
        <h2 className="text-xl font-extrabold">{t.models.title}</h2>
        <p className="text-xs text-[var(--muted-text,#52606D)] mt-0.5">
          {t.models.subtitle}
        </p>
      </div>

      {/* Policy Banner — never auto-download */}
      <div className="flex items-start gap-3 p-3.5 rounded-2xl border border-[var(--brand-secondary)]/30 bg-[var(--brand-secondary)]/10 text-xs">
        <Info className="w-4 h-4 text-[var(--brand-secondary)] shrink-0 mt-0.5" />
        <p className="leading-relaxed">{t.models.downloadLaterNote}</p>
      </div>

      {/* Smart Routing Card */}
      <Card className="p-4 flex items-center justify-between gap-4">
        <div className="flex items-center gap-3 min-w-0">
          <div className="w-10 h-10 rounded-xl bg-[var(--primary-soft,rgba(43,76,111,0.10))] text-[var(--primary-color,#2B4C6F)] flex items-center justify-center shrink-0">
            <Sparkles className="w-5 h-5" />
          </div>
          <div className="min-w-0">
            <h3 className="text-sm font-bold">{t.models.smartRoutingTitle}</h3>
            <p className="text-xs text-[var(--muted-text,#52606D)]">
              {t.models.smartRoutingDesc}
            </p>
          </div>
        </div>
        <Switch checked={smartRouting} onChange={setSmartRouting} />
      </Card>

      {/* 4 Tier Cards */}
      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        {models.map((m) => (
          <Card key={m.id} className="p-5 flex flex-col justify-between gap-4">
            <div className="space-y-3">
              <div className="flex items-start justify-between gap-2">
                <div className="flex items-center gap-2.5">
                  <div
                    className={cn(
                      'w-10 h-10 rounded-xl flex items-center justify-center shrink-0',
                      m.cloudOptional
                        ? 'bg-[var(--brand-accent)]/15 text-[var(--brand-accent)]'
                        : 'bg-[var(--primary-soft,rgba(43,76,111,0.10))] text-[var(--primary-color,#2B4C6F)]'
                    )}
                  >
                    {m.cloudOptional ? (
                      <Cloud className="w-5 h-5" />
                    ) : (
                      <Cpu className="w-5 h-5" />
                    )}
                  </div>
                  <div>
                    <div className="flex items-center gap-2">
                      <h3 className="text-sm font-extrabold">
                        {language === 'ar' ? m.nameAr : m.nameEn}
                      </h3>
                      {m.recommended && (
                        <Badge variant="primary">{t.models.recommended}</Badge>
                      )}
                    </div>
                    <p className="text-xs text-[var(--muted-text,#52606D)]">
                      {language === 'ar' ? m.subtitleAr : m.subtitleEn}
                    </p>
                  </div>
                </div>

                {statusBadge(m.status)}
              </div>

              <p className="text-xs text-[var(--muted-text,#52606D)] leading-relaxed">
                {language === 'ar' ? m.notesAr : m.notesEn}
              </p>

              <div className="flex flex-wrap items-center gap-3 text-xs pt-1">
                <span className="px-2.5 py-1 rounded-lg bg-slate-500/10 font-semibold">
                  {t.models.size}: <bdi dir="ltr">{m.sizeLabel}</bdi>
                </span>
                <span className="px-2.5 py-1 rounded-lg bg-slate-500/10 font-semibold">
                  {t.models.ram}: <bdi dir="ltr">{m.ramLabel}</bdi>
                </span>
                <Badge variant="neutral">{t.models.readyForImport}</Badge>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2 pt-3 border-t border-[var(--surface-border,#E5E0D5)]">
              {m.status === 'active' ? (
                <Button size="sm" variant="secondary" disabled>
                  <CheckCircle2 className="w-3.5 h-3.5 text-[var(--brand-secondary)]" />
                  {t.models.statusActive}
                </Button>
              ) : m.status === 'downloaded' ? (
                <Button
                  size="sm"
                  variant="primary"
                  onClick={() => handleActivate(m.id)}
                >
                  <CheckCircle2 className="w-3.5 h-3.5" />
                  {language === 'ar' ? 'تفعيل' : 'Activate'}
                </Button>
              ) : (
                <Button
                  size="sm"
                  variant="secondary"
                  disabled
                  title={t.models.downloadLaterNote}
                >
                  <Download className="w-3.5 h-3.5" />
                  {t.models.downloadLaterBtn}
                </Button>
              )}
              <Button
                size="sm"
                variant="outline"
                onClick={() => handleImportPackage()}
              >
                <FolderInput className="w-3.5 h-3.5" />
                {t.models.importBtn}
              </Button>
            </div>
          </Card>
        ))}
      </div>

      {/* .hintmodel Import / Export Drag & Drop Zone */}
      <Card
        onDragOver={(e) => {
          e.preventDefault();
          setIsDragging(true);
        }}
        onDragLeave={() => setIsDragging(false)}
        onDrop={(e) => {
          e.preventDefault();
          setIsDragging(false);
          const f = e.dataTransfer.files?.[0];
          if (f) handleImportPackage(f.name);
        }}
        className={cn(
          'p-5 border-dashed flex flex-col sm:flex-row items-center justify-between gap-4 transition-colors',
          isDragging && 'border-[var(--primary-color,#2B4C6F)] bg-[var(--brand-primary)]/5'
        )}
      >
        <div className="flex items-center gap-3">
          <div className="w-11 h-11 rounded-xl bg-[var(--brand-secondary)]/10 text-[var(--brand-secondary)] flex items-center justify-center shrink-0">
            <Package className="w-5 h-5" />
          </div>
          <div>
            <p className="text-sm font-bold">{t.models.dropZoneTitle}</p>
            <p className="text-xs text-[var(--muted-text,#52606D)]">
              {t.models.dropZoneHint}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-2 shrink-0">
          <label className="cursor-pointer">
            <input
              type="file"
              accept=".hintmodel,.zip"
              className="hidden"
              onChange={(e) => {
                const f = e.target.files?.[0];
                if (f) handleImportPackage(f.name);
              }}
            />
            <span className="inline-flex items-center gap-1.5 px-3 py-2 rounded-xl border border-[var(--surface-border,#E5E0D5)] text-xs font-semibold hover:bg-slate-500/10">
              <Upload className="w-3.5 h-3.5" />
              {t.models.importBtn}
            </span>
          </label>
          <Button
            size="sm"
            variant="ghost"
            disabled
            title={t.models.statusNotDownloaded}
          >
            <Download className="w-3.5 h-3.5" />
            {t.models.exportBtn}
          </Button>
        </div>
      </Card>

      {/* Collapsible Optional Cloud Config */}
      <Card className="p-0 overflow-hidden">
        <button
          type="button"
          onClick={() => setCloudOpen((o) => !o)}
          className="w-full px-5 py-3.5 flex items-center justify-between text-start hover:bg-slate-500/5 transition-colors"
        >
          <div className="flex items-center gap-2.5">
            <Cloud className="w-4 h-4 text-[var(--brand-accent)]" />
            <div>
              <p className="text-sm font-bold">{t.models.cloudConfigTitle}</p>
              <p className="text-xs text-[var(--muted-text,#52606D)]">
                {t.models.cloudConfigDesc}
              </p>
            </div>
          </div>
          {cloudOpen ? (
            <ChevronUp className="w-4 h-4 shrink-0" />
          ) : (
            <ChevronDown className="w-4 h-4 shrink-0" />
          )}
        </button>

        {cloudOpen && (
          <div className="px-5 pb-5 pt-2 border-t border-[var(--surface-border,#E5E0D5)] grid grid-cols-1 md:grid-cols-2 gap-4">
            <Input
              type="password"
              label={t.models.apiKeyLabel}
              value={cloudApiKey}
              onChange={(e) => setCloudConfig(e.target.value, cloudEndpoint)}
              placeholder="sk-..."
            />
            <Input
              label={t.models.endpointLabel}
              value={cloudEndpoint}
              onChange={(e) => setCloudConfig(cloudApiKey, e.target.value)}
              placeholder="https://api.example.com/v1"
            />
          </div>
        )}
      </Card>
    </div>
  );
};
