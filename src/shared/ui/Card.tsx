import React from 'react';
import { cn } from './cn';

export interface CardProps extends React.HTMLAttributes<HTMLDivElement> {
  hoverEffect?: boolean;
}

export const Card: React.FC<CardProps> = ({
  children,
  className,
  hoverEffect = false,
  ...props
}) => {
  return (
    <div
      className={cn(
        'rounded-2xl border border-[var(--surface-border)] bg-[var(--surface-card)] p-5 text-[var(--color-title)] shadow-sm transition-colors',
        hoverEffect &&
          'transition-all duration-200 hover:border-[var(--primary-color)]/50 hover:-translate-y-0.5',
        className
      )}
      {...props}
    >
      {children}
    </div>
  );
};
