import { describe, expect, it } from "vitest";
import de from "./de.json";
import en from "./en.json";
import i18n, { initI18n, languageChoices, LANGUAGES, pickLanguage } from "./index";

/** Every language file next to this test, by code. */
const languageFiles = Object.fromEntries(
  Object.entries(
    import.meta.glob<Record<string, string>>("./*.json", { eager: true, import: "default" }),
  ).map(([path, data]) => [path.slice(2, -".json".length), data]),
);

/** The app's own source files (no tests), as text. */
const sources = import.meta.glob<string>(["../**/*.{ts,tsx}", "!../**/*.test.{ts,tsx}"], {
  eager: true,
  query: "?raw",
  import: "default",
});

const flat = (o: Record<string, string>) => Object.entries(o);
const params = (s: string) => [...s.matchAll(/\{\{\s*([\w.]+)[^}]*\}\}/g)].map((m) => m[1]).sort();
const PREFIXES = [
  ...["nav.", "settings.", "about.", "errors.", "accounts.", "signIn.", "instances.", "common."],
  "play.",
  "log.",
  "tray.",
  "content.",
  "packs.",
  "backups.",
  "crash.",
  "profile.",
  "companion.",
  "bench.",
  "servers.",
  "skins.",
  "language.",
];
const both = [...flat(de), ...flat(en)];

describe("translations", () => {
  it("de and en have the same keys", () => {
    expect(Object.keys(de).sort()).toEqual(Object.keys(en).sort());
  });

  it("keys are flat and use the namespace prefixes", () => {
    for (const [k, v] of both) {
      expect(typeof v, k).toBe("string");
      expect(
        PREFIXES.some((p) => k.startsWith(p)),
        k,
      ).toBe(true);
    }
  });

  it("no translation is empty", () => {
    for (const [k, v] of both) expect(v.trim(), k).not.toBe("");
  });

  it("interpolation params match", () => {
    for (const [k, v] of flat(de)) {
      expect(params(v), k).toEqual(params((en as Record<string, string>)[k]));
    }
  });

  it("the language list is made from the files, German and English are always there", () => {
    expect(LANGUAGES).toEqual(Object.keys(languageFiles).sort());
    expect(LANGUAGES).toContain("de");
    expect(LANGUAGES).toContain("en");
  });

  it("every language has only keys English has, with the same placeholders", () => {
    const english = en as Record<string, string>;
    for (const [lang, data] of Object.entries(languageFiles)) {
      for (const [k, v] of Object.entries(data)) {
        expect(k in english, `${lang}: ${k}`).toBe(true);
        expect(typeof v, `${lang}: ${k}`).toBe("string");
        expect(params(v), `${lang}: ${k}`).toEqual(params(english[k] ?? ""));
      }
    }
  });

  it("a key a language lacks falls back to English", () => {
    initI18n("en", "en-US");
    i18n.addResourceBundle("xx", "translation", { "nav.play": "Xx" });
    const t = i18n.getFixedT("xx");
    expect(t("nav.play")).toBe("Xx");
    expect(t("about.legal")).toBe(en["about.legal"]);
    i18n.removeResourceBundle("xx", "translation");
  });

  it("every key the source names literally exists in English", () => {
    const english = en as Record<string, string>;
    const used = /\bt\(\s*["'`]([A-Za-z]\w*\.[\w.]+)["'`]|i18nKey=["']([A-Za-z]\w*\.[\w.]+)["']/g;
    const missing: string[] = [];
    let seen = 0;
    for (const [file, text] of Object.entries(sources)) {
      for (const m of text.matchAll(used)) {
        seen++;
        const key = m[1] ?? m[2];
        // A key used with `count` lives as its plural forms.
        const known = [key, `${key}_one`, `${key}_other`].some((k) => k in english);
        if (!known) missing.push(`${file}: ${key}`);
      }
    }
    expect(seen).toBeGreaterThan(50);
    expect(missing).toEqual([]);
  });

  it("picks German for de-AT and English otherwise", () => {
    expect(pickLanguage(null, "de-AT")).toBe("de");
    expect(pickLanguage(null, "fr-FR")).toBe("en");
    expect(pickLanguage("en", "de-DE")).toBe("en");
    expect(pickLanguage("de", "en-US")).toBe("de");
  });

  it("System takes the system language when there is a file for it or for its main part", () => {
    const files = ["de", "en", "fr", "pt-BR"];
    expect(pickLanguage(null, "fr-CA", files)).toBe("fr");
    expect(pickLanguage(null, "FR", files)).toBe("fr");
    expect(pickLanguage(null, "pt-BR", files)).toBe("pt-BR");
    expect(pickLanguage(null, "pt-PT", files)).toBe("en");
    expect(pickLanguage(null, "ja-JP", files)).toBe("en");
    expect(pickLanguage(null, "", files)).toBe("en");
  });

  it("a saved language without a file falls back to the system language, then English", () => {
    const files = ["de", "en", "fr"];
    expect(pickLanguage("fr", "de-AT", files)).toBe("fr");
    expect(pickLanguage("de-AT", "en-US", files)).toBe("de");
    // Saved by a version that had a file this one lacks.
    expect(pickLanguage("pt-BR", "de-AT", files)).toBe("de");
    expect(pickLanguage("it", "ja-JP", files)).toBe("en");
    expect(pickLanguage("", "fr-FR", files)).toBe("fr");
  });

  it("every language names itself in its own file", () => {
    for (const [lang, data] of Object.entries(languageFiles)) {
      expect(data["language.name"]?.trim(), lang).toBeTruthy();
    }
    expect(de["language.name"]).toBe("Deutsch");
    expect(en["language.name"]).toBe("English");
  });

  it("the choices are every file with its own name, sorted by that name", () => {
    expect(languageChoices()).toEqual([
      { code: "de", name: "Deutsch" },
      { code: "en", name: "English" },
    ]);
    // The name never follows the UI language.
    initI18n("en", "en-US");
    expect(languageChoices()[0].name).toBe("Deutsch");
    // A code without a name shows as its code.
    expect(languageChoices(["en", "xx", "de"]).map((c) => c.name)).toEqual([
      "Deutsch",
      "English",
      "xx",
    ]);
  });

  it("<html lang> follows the language in use", () => {
    initI18n("de", "en-US");
    expect(document.documentElement.lang).toBe("de");
    initI18n("pt-BR", "en-US");
    expect(document.documentElement.lang).toBe("en");
    expect(i18n.language).toBe("en");
  });

  it("en.json uses US spelling", () => {
    const uk =
      /\b(colour|behaviour|centre|licence|organis\w*|cancelled|favourite|grey|catalogue|programme|initialis\w*|recognis\w*|customis\w*)\b/i;
    for (const [k, v] of flat(en)) expect(uk.test(v), `${k}: ${v}`).toBe(false);
  });

  it("no string has an exclamation mark or an emoji", () => {
    for (const [k, v] of both) {
      expect(v.includes("!"), k).toBe(false);
      expect(/\p{Extended_Pictographic}/u.test(v), k).toBe(false);
    }
  });

  it("no dash is used as a separator", () => {
    for (const [k, v] of both) expect(/ [-–—] /.test(v), `${k}: ${v}`).toBe(false);
  });

  it("German never addresses the user formally", () => {
    for (const [k, v] of flat(de)) expect(/\bSie\b|\bIhr\w*\b/.test(v), `${k}: ${v}`).toBe(false);
  });

  it("the legal line is the same in both languages and the game name stays out of everything else", () => {
    expect(de["about.legal"]).toBe("Not an official Minecraft product.");
    expect(en["about.legal"]).toBe("Not an official Minecraft product.");
    for (const [k, v] of both) {
      // The factual references to the game's name (DESIGN.md 12, 11.5): the product the account
      // must own and the name of Mojang's profile page.
      if (!["about.legal", "errors.gameNotOwned.title", "errors.noProfile.body"].includes(k)) {
        expect(v, k).not.toMatch(/minecraft/i);
      }
    }
  });
});
