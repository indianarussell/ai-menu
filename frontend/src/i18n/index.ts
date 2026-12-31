import { useCallback } from 'react';
import { create } from 'zustand';
import { readJson, writeJson } from '../shared/storage';

export const LANGUAGES = [
  { code: 'en', label: 'English' },
  { code: 'ms', label: 'Bahasa Melayu' },
  { code: 'zh', label: '简体中文' },
] as const;
export type Language = (typeof LANGUAGES)[number]['code'];

const KEY = 'kopi-language';
const stored = readJson<string>(KEY, 'en');

export const useLanguage = create<{ language: Language; choose: (language: Language) => void }>(
  (set) => ({
    language: LANGUAGES.find(({ code }) => code === stored)?.code ?? 'en',
    choose: (language) => {
      writeJson(KEY, language);
      document.documentElement.lang = language;
      set({ language });
    },
  }),
);
document.documentElement.lang = useLanguage.getState().language;

/** English has every text. The others may miss some and fall back to it. */
export type Texts<Key extends string> = Record<'en', Record<Key, string>> &
  Record<Exclude<Language, 'en'>, Partial<Record<Key, string>>>;
type Values = Record<string, string | number>;
export type Translate<Key extends string> = (key: Key, values?: Values) => string;

export function translate<Key extends string>(
  texts: Texts<Key>,
  language: Language,
  key: Key,
  values: Values = {},
): string {
  const text = texts[language][key] ?? texts.en[key];
  return text.replace(/\{(\w+)\}/g, (whole, name: string) => String(values[name] ?? whole));
}

export function useTexts<Key extends string>(texts: Texts<Key>): Translate<Key> {
  const language = useLanguage((state) => state.language);
  // The same function until the language changes, so it can be a dependency.
  return useCallback((key, values) => translate(texts, language, key, values), [texts, language]);
}
