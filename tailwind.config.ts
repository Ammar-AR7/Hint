import type { Config } from 'tailwindcss';

export default {
  content: ['./index.html', './src/**/*.{js,ts,jsx,tsx}'],
  darkMode: 'class',
  theme: {
    extend: {
      colors: {
        background: 'var(--background)',
        foreground: 'var(--foreground)',
        card: {
          DEFAULT: 'var(--surface-card, #ffffff)',
          foreground: 'var(--foreground, #0f172a)',
        },
        border: 'var(--surface-border, #d5e4e3)',
        muted: {
          DEFAULT: 'var(--surface-card, #f2f8f8)',
          foreground: 'var(--muted-text, #475569)',
        },
        primary: {
          50: '#f0fdfa',
          100: '#ccfbf1',
          500: 'var(--primary-color, #0d9488)',
          600: 'var(--primary-hover, #0f766e)',
          700: 'var(--primary-active, #115e59)',
        },
      },
      fontFamily: {
        sans: ['var(--font-family)', 'Cairo', 'Tajawal', 'Segoe UI', 'Tahoma', 'system-ui', 'sans-serif'],
        ar: ['var(--font-ar)', 'Cairo', 'Tajawal', 'Tahoma', 'system-ui', 'sans-serif'],
        en: ['var(--font-en)', 'Inter', 'Segoe UI', 'Roboto', 'system-ui', 'sans-serif'],
      },
      screens: {
        xs: '480px',
      },
    },
  },
  plugins: [],
} satisfies Config;
