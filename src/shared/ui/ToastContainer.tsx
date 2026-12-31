import React from 'react';
import { AlertTriangle, CheckCircle2, Info, X, XCircle } from 'lucide-react';
import { cn } from './cn';

export type ToastVariant = 'info' | 'success' | 'warning' | 'danger';

export interface ToastItem {
  id: string;
  title: string;
  description?: string;
  variant: ToastVariant;
}

export interface ToastContainerProps {
  toasts?: ToastItem[];
  onDismiss?: (id: string) => void;
  isRtl?: boolean;
  className?: string;
}

const TOAST_ICONS: Record<ToastVariant, React.ReactNode> = {
  info: <Info className="w-4 h-4 text-[var(--primary-color,#0EA5E9)]" />,
  success: <CheckCircle2 className="w-4 h-4 text-emerald-500" />,
  warning: <AlertTriangle className="w-4 h-4 text-amber-500" />,
  danger: <XCircle className="w-4 h-4 text-rose-500" />,
};

export const ToastContainer: React.FC<ToastContainerProps> = ({
  toasts = [],
  onDismiss,
  isRtl = true,
  className,
}) => {
  if (toasts.length === 0) return null;

  return (
    <div
      dir={isRtl ? 'rtl' : 'ltr'}
      className={cn(
        'fixed top-16 z-[100] w-80 max-w-[calc(100vw-2rem)] flex flex-col gap-2',
        isRtl ? 'left-4 sm:left-6' : 'right-4 sm:right-6',
        className
      )}
    >
      {toasts.map((toast) => (
        <div
          key={toast.id}
          role="status"
          className="rounded-2xl border border-[var(--surface-border,#e2e6f0)] bg-[var(--surface-card,#fcfcfe)] p-3.5 shadow-xl flex items-start gap-3 transition-all"
        >
          <div className="w-8 h-8 rounded-xl bg-[var(--primary-soft,rgba(14,165,233,0.14))] border border-[var(--primary-color,#0EA5E9)]/20 flex items-center justify-center shrink-0">
            {TOAST_ICONS[toast.variant]}
          </div>
          <div className="flex-1 min-w-0">
            <p className="text-xs font-bold text-[var(--foreground,#0f172a)] truncate">
              {toast.title}
            </p>
            {toast.description && (
              <p className="text-[11px] text-[var(--muted-text,#475569)] mt-0.5 leading-relaxed line-clamp-2">
                {toast.description}
              </p>
            )}
          </div>
          {onDismiss && (
            <button
              type="button"
              onClick={() => onDismiss(toast.id)}
              aria-label={isRtl ? 'إغلاق التنبيه' : 'Dismiss notification'}
              className="p-1 rounded-lg text-[var(--muted-text,#475569)] hover:text-[var(--foreground,#0f172a)] hover:bg-slate-500/10 transition-colors shrink-0"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          )}
        </div>
      ))}
    </div>
  );
};
