import { VECTOR_LANGUAGES, vectorLanguage } from '../../i18n';

export const EXTRA_LANGUAGES = VECTOR_LANGUAGES;

export async function extraStrings(lang: string): Promise<Record<string, string>> {
  const code = vectorLanguage(lang);
  if (!code) return {};
  const table = (await import(`./locales/${code}.json`)) as { default: Record<string, string> };
  return table.default;
}
