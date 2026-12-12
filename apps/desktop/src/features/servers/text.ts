import type { TFunction } from "i18next";

/** Longest texts the dialog shows of what a server or a list says (the core cuts them too). */
export const LIMITS = { name: 64, address: 255, version: 64, motd: 128, player: 32 } as const;

/** Player names named in the caption before "and N more". */
const NAMED_PLAYERS = 3;

/** A formatting code: the section sign (U+00A7) and the character after it. */
const FORMAT = /\xa7[\s\S]?/gu;
/**
 * Control, bidi, invisible and line separator characters: C0 and C1 controls, soft hyphen,
 * U+061C, U+180E, U+200B to U+200F, U+2028 to U+202E, U+2060 to U+206F, U+FEFF, U+FFF9 to U+FFFB.
 */
const HIDDEN =
  /[\x00-\x1f\x7f-\x9f\xad\u{61c}\u{180e}\u{200b}-\u{200f}\u{2028}-\u{202e}\u{2060}-\u{206f}\u{feff}\u{fff9}-\u{fffb}]/gu;

/**
 * Text from a server or a server list as it may be shown: without formatting codes, control, bidi
 * and invisible characters, trimmed, at most `max` characters. The core does the same; this is
 * the view's own guard, so an older or changed backend never puts more on screen.
 */
export function plainText(text: string, max: number): string {
  const clean = text.replace(FORMAT, "").replace(HIDDEN, "").trim();
  const chars = Array.from(clean);
  return chars.length > max ? chars.slice(0, max).join("") : clean;
}

/**
 * "Mira_K, Tobi and 4 more" from the sample the server sent and its player count: at most three
 * names, the rest counted. `null` without any name.
 */
export function playerCaption(
  names: string[],
  online: number | null,
  lang: string,
  t: TFunction,
): string | null {
  const shown = names
    .slice(0, 12)
    .map((n) => plainText(n, LIMITS.player))
    .filter((n) => n !== "");
  if (shown.length === 0) return null;
  const named = shown.slice(0, NAMED_PLAYERS);
  const rest = Math.max(online ?? 0, shown.length) - named.length;
  if (rest <= 0) return new Intl.ListFormat(lang, { type: "conjunction" }).format(named);
  return t("servers.players.more", { names: named.join(", "), count: rest });
}
