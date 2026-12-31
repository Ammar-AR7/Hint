import React, { useEffect, useState } from 'react';
import { ScanText } from 'lucide-react';
import { useAppStore } from '@/store/useAppStore';
import { getTranslations } from '@/core/i18n';
import { emit } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';
import {
  closeFloatingWindow,
  isTauriRuntime,
  triggerRegionOcr,
} from '@/hooks/useHintIpc';

interface Point {
  x: number;
  y: number;
}

export const RegionCapture: React.FC = () => {
  const { language } = useAppStore();
  const t = getTranslations(language);

  const [start, setStart] = useState<Point | null>(null);
  const [current, setCurrent] = useState<Point | null>(null);
  const [dragging, setDragging] = useState(false);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        closeFloatingWindow('region-capture');
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const rect =
    start && current
      ? {
          x: Math.min(start.x, current.x),
          y: Math.min(start.y, current.y),
          width: Math.abs(current.x - start.x),
          height: Math.abs(current.y - start.y),
        }
      : null;

  const handleMouseDown = (e: React.MouseEvent) => {
    setStart({ x: e.clientX, y: e.clientY });
    setCurrent({ x: e.clientX, y: e.clientY });
    setDragging(true);
  };

  const handleMouseMove = (e: React.MouseEvent) => {
    if (!dragging) return;
    setCurrent({ x: e.clientX, y: e.clientY });
  };

  const handleMouseUp = async () => {
    if (!dragging) return;
    setDragging(false);
    if (rect && rect.width > 8 && rect.height > 8) {
      const rx = Math.round(rect.x);
      const ry = Math.round(rect.y);
      const rw = Math.round(rect.width);
      const rh = Math.round(rect.height);
      const ocrText = await triggerRegionOcr({
        x: rx,
        y: ry,
        width: rw,
        height: rh,
      });
      await closeFloatingWindow('region-capture');
      if (isTauriRuntime()) {
        await invoke('show_translation_popup', { x: rx, y: ry + rh + 8 });
        if (ocrText && ocrText.trim()) {
          await emit('hint://instant-translate-text', { text: ocrText.trim() });
        }
      }
      return;
    }
    await closeFloatingWindow('region-capture');
  };

  return (
    <div
      dir={language === 'ar' ? 'rtl' : 'ltr'}
      onMouseDown={handleMouseDown}
      onMouseMove={handleMouseMove}
      onMouseUp={handleMouseUp}
      className="fixed inset-0 bg-[#161B22]/45 cursor-crosshair select-none overflow-hidden"
    >
      {/* Hint pill */}
      <div className="absolute top-6 left-1/2 -translate-x-1/2 inline-flex items-center gap-2 px-4 py-2 rounded-full bg-[#1F2630]/95 text-white text-xs font-semibold border border-white/15 shadow-xl pointer-events-none">
        <ScanText className="w-4 h-4 text-[var(--brand-secondary)]" />
        <span>{t.floating.regionHint}</span>
      </div>

      {/* Selection rectangle */}
      {rect && rect.width > 2 && rect.height > 2 && (
        <div
          style={{
            left: rect.x,
            top: rect.y,
            width: rect.width,
            height: rect.height,
          }}
          className="absolute border-2 border-[var(--brand-secondary)] bg-[var(--brand-secondary)]/15 pointer-events-none"
        >
          <div
            dir="ltr"
            className="absolute -bottom-7 start-0 px-2 py-0.5 rounded-md bg-[var(--brand-primary)] text-white text-[11px] font-mono font-bold shadow"
          >
            {Math.round(rect.width)} × {Math.round(rect.height)}
          </div>
        </div>
      )}
    </div>
  );
};
