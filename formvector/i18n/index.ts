export const VECTOR_LANGUAGES = ['es', 'es-MX', 'pt-BR', 'fr', 'fr-CA', 'de', 'it', 'nl', 'da', 'fi', 'nb', 'sv', 'ru', 'pl', 'cs', 'hu', 'uk', 'tr', 'zh-Hans', 'zh-Hant', 'ja', 'ko', 'id', 'th', 'vi', 'el', 'sr-Latn', 'ar', 'hi'] as const;
export type VectorLanguage = (typeof VECTOR_LANGUAGES)[number];

export const isVectorLanguage = (code: string): code is VectorLanguage => (VECTOR_LANGUAGES as readonly string[]).includes(code);

export const LANGUAGE_ALIASES: Readonly<Record<string, VectorLanguage>> = { 'zh-CN': 'zh-Hans', 'zh-SG': 'zh-Hans', 'zh-TW': 'zh-Hant', 'zh-HK': 'zh-Hant', 'pt': 'pt-BR', 'no': 'nb', 'sr': 'sr-Latn', 'sr-Latn-RS': 'sr-Latn' };
export const vectorLanguage = (code: string): VectorLanguage | null => (isVectorLanguage(code) ? code : LANGUAGE_ALIASES[code] ?? null);

export async function vectorStrings(lang: string): Promise<Record<string, string>> {
  const code = vectorLanguage(lang);
  if (!code) return {};
  const table = (await import(`./locales/${code}.json`)) as { default: Record<string, string> };
  return table.default;
}
