export type SupportedTheme = 'light' | 'dark';
export type SupportedLanguage = 'ar' | 'en';

export interface CustomColorPalette {
  canvasBg: string;
  cardBg: string;
  cardBorder: string;
  titleColor: string;
  mutedColor: string;
  primaryAccent: string;
}

export interface ThemePreset {
  id: string;
  nameAr: string;
  nameEn: string;
  accent: string;
  light: CustomColorPalette;
  dark: CustomColorPalette;
}

// Hint Official Default Palettes (Warm Morning Paper & Calm Evening Desk)
export const DEFAULT_LIGHT_PALETTE: CustomColorPalette = {
  canvasBg: '#F6F4EF',
  cardBg: '#FFFFFF',
  cardBorder: '#E5E0D5',
  titleColor: '#1F2933',
  mutedColor: '#52606D',
  primaryAccent: '#2B4C6F',
};

export const DEFAULT_DARK_PALETTE: CustomColorPalette = {
  canvasBg: '#161B22',
  cardBg: '#1F2630',
  cardBorder: '#2D3643',
  titleColor: '#ECE8E1',
  mutedColor: '#9AA5B1',
  primaryAccent: '#5B88B8',
};

export const DEFAULT_SWATCHES: string[] = [
  '#2B4C6F',
  '#5B88B8',
  '#3B8070',
  '#4EA390',
  '#D99B52',
  '#E2AC69',
  '#4F46E5',
  '#0EA5E9',
  '#2D6A4F',
  '#9D5C63',
  '#64748B',
  '#1F2933',
];

export function parseHexRgb(
  hex: string,
  fallback = { r: 43, g: 76, b: 111 }
): { r: number; g: number; b: number } {
  if (!hex || typeof hex !== 'string') return fallback;
  const clean = hex.replace('#', '').trim();
  let r = fallback.r;
  let g = fallback.g;
  let b = fallback.b;
  if (clean.length === 3) {
    r = parseInt(clean[0] + clean[0], 16);
    g = parseInt(clean[1] + clean[1], 16);
    b = parseInt(clean[2] + clean[2], 16);
  } else if (clean.length >= 6) {
    r = parseInt(clean.substring(0, 2), 16);
    g = parseInt(clean.substring(2, 4), 16);
    b = parseInt(clean.substring(4, 6), 16);
  }
  if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) return fallback;
  return { r, g, b };
}

export function getHsl(r: number, g: number, b: number): { h: number; s: number; l: number } {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  let h = 0;
  let s = 0;
  const l = (max + min) / 2;
  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    switch (max) {
      case rn:
        h = ((gn - bn) / d + (gn < bn ? 6 : 0)) / 6;
        break;
      case gn:
        h = ((bn - rn) / d + 2) / 6;
        break;
      case bn:
        h = ((rn - gn) / d + 4) / 6;
        break;
    }
    h *= 360;
  }
  return { h, s, l };
}

export function hslToHex(h: number, s: number, l: number): string {
  const hue = ((h % 360) + 360) % 360;
  const sat = Math.max(0, Math.min(1, s));
  const lig = Math.max(0, Math.min(1, l));
  const c = (1 - Math.abs(2 * lig - 1)) * sat;
  const x = c * (1 - Math.abs(((hue / 60) % 2) - 1));
  const m = lig - c / 2;
  let r = 0;
  let g = 0;
  let b = 0;
  if (hue < 60) {
    r = c;
    g = x;
  } else if (hue < 120) {
    r = x;
    g = c;
  } else if (hue < 180) {
    g = c;
    b = x;
  } else if (hue < 240) {
    g = x;
    b = c;
  } else if (hue < 300) {
    r = x;
    b = c;
  } else {
    r = c;
    b = x;
  }
  const red = Math.round((r + m) * 255)
    .toString(16)
    .padStart(2, '0');
  const green = Math.round((g + m) * 255)
    .toString(16)
    .padStart(2, '0');
  const blue = Math.round((b + m) * 255)
    .toString(16)
    .padStart(2, '0');
  return `#${red}${green}${blue}`.toUpperCase();
}

export function calculateLuminance(hex: string): number {
  if (!hex || typeof hex !== 'string') return 0;
  const { r, g, b } = parseHexRgb(hex, { r: 0, g: 0, b: 0 });
  return (0.299 * r + 0.587 * g + 0.114 * b) / 255;
}

export function calculateRelativeLuminance(hex: string): number {
  const { r, g, b } = parseHexRgb(hex, { r: 0, g: 0, b: 0 });
  const toLinear = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * toLinear(r) + 0.7152 * toLinear(g) + 0.0722 * toLinear(b);
}

export function getContrastRatio(hex1: string, hex2: string): number {
  const l1 = calculateRelativeLuminance(hex1);
  const l2 = calculateRelativeLuminance(hex2);
  const lighter = Math.max(l1, l2);
  const darker = Math.min(l1, l2);
  return (lighter + 0.05) / (darker + 0.05);
}

export function deriveHoverAccent(hex: string, dark: boolean): string {
  const { r, g, b } = parseHexRgb(hex);
  const { h, s, l } = getHsl(r, g, b);
  const nextL = dark ? Math.min(0.88, l + 0.1) : Math.max(0.12, l - 0.09);
  return hslToHex(h, s, nextL);
}

export function getAccessibleTextOnBg(bgHex: string): '#FFFFFF' | '#1F2933' {
  const contrastWhite = getContrastRatio(bgHex, '#FFFFFF');
  const contrastDark = getContrastRatio(bgHex, '#1F2933');
  return contrastWhite >= contrastDark * 0.85 ? '#FFFFFF' : '#1F2933';
}

export function hexToRgba(hex: string, alpha: number): string {
  const { r, g, b } = parseHexRgb(hex);
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}

export function getPaletteContrastReport(palette: CustomColorPalette): {
  titleRatio: number;
  mutedRatio: number;
  accentRatio: number;
  grade: 'AAA' | 'AA' | 'Low';
} {
  const titleRatio = Number(getContrastRatio(palette.titleColor, palette.cardBg).toFixed(1));
  const mutedRatio = Number(getContrastRatio(palette.mutedColor, palette.cardBg).toFixed(1));
  const accentRatio = Number(getContrastRatio(palette.primaryAccent, palette.cardBg).toFixed(1));
  const grade =
    titleRatio >= 7.0 && mutedRatio >= 4.0
      ? 'AAA'
      : titleRatio >= 4.5
        ? 'AA'
        : 'Low';
  return { titleRatio, mutedRatio, accentRatio, grade };
}

export const THEME_PRESETS: ThemePreset[] = [
  {
    id: 'morning-blue',
    nameAr: 'أزرق الصباح (الافتراضي)',
    nameEn: 'Morning Blue (Default)',
    accent: '#2B4C6F',
    light: { ...DEFAULT_LIGHT_PALETTE },
    dark: { ...DEFAULT_DARK_PALETTE },
  },
  {
    id: 'offline-teal',
    nameAr: 'تيل العمل الهادئ',
    nameEn: 'Offline Teal',
    accent: '#3B8070',
    light: {
      canvasBg: '#F2F6F4',
      cardBg: '#FFFFFF',
      cardBorder: '#D8E4DF',
      titleColor: '#1B2A26',
      mutedColor: '#4B635C',
      primaryAccent: '#3B8070',
    },
    dark: {
      canvasBg: '#121C19',
      cardBg: '#1A2723',
      cardBorder: '#273A34',
      titleColor: '#E6F0EC',
      mutedColor: '#91ABA2',
      primaryAccent: '#4EA390',
    },
  },
  {
    id: 'hint-amber',
    nameAr: 'كهرمان دافئ',
    nameEn: 'Warm Amber',
    accent: '#C48132',
    light: {
      canvasBg: '#F9F4EC',
      cardBg: '#FFFFFF',
      cardBorder: '#EAE0CE',
      titleColor: '#2B2118',
      mutedColor: '#695848',
      primaryAccent: '#C48132',
    },
    dark: {
      canvasBg: '#1B1712',
      cardBg: '#241F18',
      cardBorder: '#372F24',
      titleColor: '#F3ECE2',
      mutedColor: '#B2A390',
      primaryAccent: '#E2AC69',
    },
  },
  {
    id: 'slate-indigo',
    nameAr: 'إنديجو هادئ',
    nameEn: 'Calm Indigo',
    accent: '#4F5D95',
    light: {
      canvasBg: '#F3F4F8',
      cardBg: '#FFFFFF',
      cardBorder: '#DFE2EE',
      titleColor: '#1E2335',
      mutedColor: '#555E7A',
      primaryAccent: '#4F5D95',
    },
    dark: {
      canvasBg: '#141722',
      cardBg: '#1C2030',
      cardBorder: '#2B3146',
      titleColor: '#EAEDF5',
      mutedColor: '#9AA3BC',
      primaryAccent: '#7C8FD1',
    },
  },
  {
    id: 'forest-sage',
    nameAr: 'أخضر حكيم',
    nameEn: 'Forest Sage',
    accent: '#4A6E57',
    light: {
      canvasBg: '#F4F6F2',
      cardBg: '#FFFFFF',
      cardBorder: '#DEE3D9',
      titleColor: '#1F2A22',
      mutedColor: '#536257',
      primaryAccent: '#4A6E57',
    },
    dark: {
      canvasBg: '#141B16',
      cardBg: '#1C251F',
      cardBorder: '#2B3830',
      titleColor: '#E9EFEA',
      mutedColor: '#98A89D',
      primaryAccent: '#6FA382',
    },
  },
  {
    id: 'rose-paper',
    nameAr: 'وردي ورقي',
    nameEn: 'Rose Paper',
    accent: '#8E4B57',
    light: {
      canvasBg: '#F8F2F3',
      cardBg: '#FFFFFF',
      cardBorder: '#E7DADF',
      titleColor: '#2D1E22',
      mutedColor: '#6B5259',
      primaryAccent: '#8E4B57',
    },
    dark: {
      canvasBg: '#1C1417',
      cardBg: '#261C20',
      cardBorder: '#3A2A30',
      titleColor: '#F4EAED',
      mutedColor: '#B59AA3',
      primaryAccent: '#C97B89',
    },
  },
];

export function normalizeHex6(hex: string): string | null {
  const trimmed = hex.trim().toUpperCase();
  const clean = trimmed.startsWith('#') ? trimmed : `#${trimmed}`;
  return /^#[0-9A-F]{6}$/.test(clean) ? clean : null;
}

export function isDarkPalette(theme: SupportedTheme): boolean {
  return theme === 'dark';
}
