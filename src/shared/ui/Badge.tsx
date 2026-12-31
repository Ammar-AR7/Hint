import React from 'react';
import { cn } from './cn';

export interface BadgeProps extends React.HTMLAttributes<HTMLSpanElement> {
  variant?: 'primary' | 'success' | 'warning' | 'danger' | 'neutral';
}

export const Badge: React.FC<BadgeProps> = ({
  children,
  className,
  variant = 'primary',
  ...props
}) => {
  const baseStyles =
    'inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-xs font-semibold border whitespace-nowrap';

  const variants = {
    primary:
      'bg-[var(--primary-soft)] text-[var(--brand-primary)] border-[var(--brand-primary)]/25',
    success:
      'bg-[var(--brand-secondary)]/12 text-[var(--brand-secondary)] border-[var(--brand-secondary)]/30',
    warning:
      'bg-[var(--brand-accent)]/12 text-[var(--brand-accent)] border-[var(--brand-accent)]/35',
    danger:
      'bg-rose-500/10 text-rose-700 dark:text-rose-300 border-rose-500/25',
    neutral:
      'bg-slate-500/10 text-[var(--text-muted)] border-[var(--border-subtle)]',
  };

  return (
    <span className={cn(baseStyles, variants[variant], className)} {...props}>
      {children}
    </span>
  );
};
