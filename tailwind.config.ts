import type { Config } from 'tailwindcss';

export default {
  content: ['./index.html', './src/**/*.{js,ts,jsx,tsx}'],
  darkMode: 'class',
  theme: {
    extend: {
      colors: {
        // Official Hint Visual Identity Tokens
        'morning-blue': {
          DEFAULT: '#2B4C6F',
          hover: '#223E5C',
          active: '#1A314A',
          soft: 'rgba(43, 76, 111, 0.12)',
        },
        'offline-teal': {
          DEFAULT: '#3B8070',
          hover: '#30695C',
          soft: 'rgba(59, 128, 112, 0.14)',
        },
        'morning-paper': '#F6F4EF',
        'calm-charcoal': '#1F2933',
        'hint-amber': {
          DEFAULT: '#D99B52',
          soft: 'rgba(217, 155, 82, 0.16)',
        },
        'paper-border': '#E5E0D5',

        // Semantic CSS Variable Bindings
        background: 'var(--background)',
        foreground: 'var(--foreground)',
        card: {
          DEFAULT: 'var(--surface-card, #FFFFFF)',
          foreground: 'var(--foreground, #1F2933)',
        },
        border: 'var(--surface-border, #E5E0D5)',
        muted: {
          DEFAULT: 'var(--surface-card, #F6F4EF)',
          foreground: 'var(--muted-text, #52606D)',
        },
        primary: {
          50: '#EEF3F8',
          100: '#D8E3EE',
          500: 'var(--primary-color, #2B4C6F)',
          600: 'var(--primary-hover, #223E5C)',
          700: 'var(--primary-active, #1A314A)',
        },
      },
      fontFamily: {
        sans: ['var(--font-body)', 'Noto Sans Arabic', 'IBM Plex Sans Arabic', 'Segoe UI', 'system-ui', 'sans-serif'],
        heading: ['var(--font-heading)', 'IBM Plex Sans Arabic', 'Segoe UI', 'system-ui', 'sans-serif'],
        ar: ['var(--font-ar)', 'Noto Sans Arabic', 'IBM Plex Sans Arabic', 'Tahoma', 'system-ui', 'sans-serif'],
        en: ['var(--font-en)', 'IBM Plex Sans Arabic', 'Inter', 'Segoe UI', 'system-ui', 'sans-serif'],
        mono: ['JetBrains Mono', 'Cascadia Code', 'Consolas', 'monospace'],
      },
      screens: {
        xs: '480px',
      },
    },
  },
  plugins: [],
} satisfies Config;
