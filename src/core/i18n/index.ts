import { ar, en, type TranslationDict } from './translations';
import type { Language } from '@/types';

const dicts: Record<Language, TranslationDict> = { ar, en };

export function getTranslations(lang: Language): TranslationDict {
  return dicts[lang] ?? ar;
}

export { ar, en };
export type { TranslationDict };
