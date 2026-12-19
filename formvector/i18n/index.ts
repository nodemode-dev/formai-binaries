export const VECTOR_LANGUAGES = ['es', 'es-MX', 'pt-BR', 'fr', 'fr-CA', 'de', 'it', 'nl', 'da', 'fi', 'nb', 'sv', 'ru', 'pl', 'cs', 'hu', 'uk', 'tr', 'zh-Hans', 'zh-Hant', 'ja', 'ko', 'id', 'th', 'vi'] as const;
export type VectorLanguage = (typeof VECTOR_LANGUAGES)[number];

export const isVectorLanguage = (code: string): code is VectorLanguage => (VECTOR_LANGUAGES as readonly string[]).includes(code);

export async function vectorStrings(code: string): Promise<Record<string, string>> {
  if (!isVectorLanguage(code)) return {};
  const table = (await import(`./locales/${code}.json`)) as { default: Record<string, string> };
  return table.default;
}
