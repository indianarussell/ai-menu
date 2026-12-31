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

type LanguageState = {
  language: Language;
  choose: (language: Language) => void;
  /** Goes up when a translation arrives, so the page shows it. */
  arrived: number;
};

export const useLanguage = create<LanguageState>(
  (set) => ({
    arrived: 0,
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
type Translation<Key extends string> = Partial<Record<Key, string>>;
type Load<Key extends string> = () => Promise<{ default: Translation<Key> }>;

/** Texts whose translations are downloaded when somebody uses that language. English shows until then. */
export function textsOnDemand<Key extends string>(
  en: Record<Key, string>,
  others: Record<Exclude<Language, 'en'>, Load<Key>>,
): Texts<Key> {
  const texts: Texts<Key> = { en, ms: {}, zh: {} };
  const asked = new Set<Language>(['en']);
  const get = (language: Language) => {
    if (language === 'en' || asked.has(language)) return;
    asked.add(language);
    others[language]().then(
      ({ default: translation }) => {
        texts[language] = translation;
        useLanguage.setState(({ arrived }) => ({ arrived: arrived + 1 }));
      },
      () => {
        asked.delete(language);
        setTimeout(() => get(useLanguage.getState().language), 3_000);
      },
    );
  };
  get(useLanguage.getState().language);
  useLanguage.subscribe(({ language }) => get(language));
  return texts;
}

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
  const arrived = useLanguage((state) => state.arrived);
  // The same function until the texts change, so it can be a dependency.
  return useCallback(
    (key, values) => translate(texts, language, key, values),
    // `arrived` says that `texts` has changed inside.
    [texts, language, arrived],
  );
}
