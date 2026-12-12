import i18n from "i18next";
import { initReactI18next } from "react-i18next";

/** Every `<code>.json` next to this file is a language; a new language is just a new file. */
const files = import.meta.glob<Record<string, string>>("./*.json", {
  eager: true,
  import: "default",
});
const resources = Object.fromEntries(
  Object.entries(files).map(([path, translation]) => [
    path.slice(2, -".json".length),
    { translation },
  ]),
);

/** The language codes there are files for, sorted. German and English are complete (checked by
 * a test); any other language falls back to English key by key. */
export const LANGUAGES: readonly string[] = Object.keys(resources).sort();

/**
 * What the settings offer: every language with its own name (`language.name` in its own file, the
 * code without one), sorted by that name.
 */
export function languageChoices(
  available: readonly string[] = LANGUAGES,
): { code: string; name: string }[] {
  return available
    .map((code) => ({ code, name: NAMES[code] ?? code }))
    .sort((a, b) => a.name.localeCompare(b.name));
}

/** Each file's own name, read once: i18next changes the resource objects it is given. */
const NAMES: Record<string, string | undefined> = Object.fromEntries(
  Object.entries(resources).map(([code, { translation }]) => [code, translation["language.name"]]),
);

/** A language code as the settings store it (`de`, `pt-BR`); there may be no file for it. */
export type Lang = string;

/** The file for a code: the code itself, else its main part (`de-AT` is `de`); null without one. */
function fileFor(code: string, available: readonly string[]): string | null {
  if (available.includes(code)) return code;
  const main = code.split("-")[0].toLowerCase();
  return available.includes(main) ? main : null;
}

/**
 * The saved language if there is a file for it; otherwise (System, or a code saved by a version
 * that had a file this one lacks) the system language if there is one for it; otherwise English.
 */
export function pickLanguage(
  setting: Lang | null,
  navigatorLanguage: string,
  available: readonly string[] = LANGUAGES,
): string {
  return (
    (setting ? fileFor(setting, available) : null) ?? fileFor(navigatorLanguage, available) ?? "en"
  );
}

/** Switches the UI language and `<html lang>`. */
export function setLanguage(lang: Lang): void {
  document.documentElement.lang = lang;
  if (i18n.language !== lang) void i18n.changeLanguage(lang);
}

/** Flat keys with prefixes (`nav.`, `settings.` ...): no key separator. Synchronous, resources are bundled. */
export function initI18n(language: Lang | null, navigatorLanguage: string): typeof i18n {
  const lng = pickLanguage(language, navigatorLanguage);
  if (i18n.isInitialized) {
    setLanguage(lng);
    return i18n;
  }
  void i18n.use(initReactI18next).init({
    lng,
    fallbackLng: "en",
    resources,
    keySeparator: false,
    nsSeparator: false,
    interpolation: { escapeValue: false },
    initAsync: false,
  });
  document.documentElement.lang = lng;
  return i18n;
}

export default i18n;
