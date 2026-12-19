import { VECTOR_LANGUAGES, isVectorLanguage } from '../../i18n';

export const EXTRA_LANGUAGES = VECTOR_LANGUAGES;

export async function extraStrings(code: string): Promise<Record<string, string>> {
  if (!isVectorLanguage(code)) return {};
  const table = (await import(`./locales/${code}.json`)) as { default: Record<string, string> };
  return table.default;
}
