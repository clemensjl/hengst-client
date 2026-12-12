import { beforeEach, describe, expect, it } from "vitest";
import i18n, { initI18n } from "@/i18n";
import { LIMITS, plainText, playerCaption } from "./text";

beforeEach(() => {
  initI18n("en", "en-US");
});

/** The section sign that starts a formatting code. */
const S = "\xa7";

describe("plainText", () => {
  it("drops formatting codes, also a lone one at the end", () => {
    expect(plainText(`${S}aGreen ${S}lbold${S}`, 128)).toBe("Green bold");
  });

  it("drops control, bidi and invisible characters", () => {
    expect(plainText("a\x00b\x1bc\u{202e}d\u{200b}e\u{2066}f\u{feff}g\x85h", 128)).toBe("abcdefgh");
    expect(plainText("line\u{2028}two\nthree", 128)).toBe("linetwothree");
  });

  it("trims and cuts by characters, not UTF-16 units", () => {
    expect(plainText("   x   ", 10)).toBe("x");
    expect(plainText("\u{1F600}".repeat(5), 3)).toBe("\u{1F600}".repeat(3));
    expect(Array.from(plainText("m".repeat(500), LIMITS.motd))).toHaveLength(128);
  });

  it("leaves markup as text", () => {
    expect(plainText("<b>hi</b>", 128)).toBe("<b>hi</b>");
  });
});

describe("playerCaption", () => {
  const t = i18n.t.bind(i18n);

  it("names up to three players and counts the rest from the player count", () => {
    expect(playerCaption(["Mira_K", "Tobi"], 6, "en", t)).toBe("Mira_K, Tobi and 4 more");
    expect(playerCaption(["A", "B", "C", "D", "E"], 5, "en", t)).toBe("A, B, C and 2 more");
  });

  it("lists everyone when all are named", () => {
    expect(playerCaption(["Mira_K", "Tobi"], 2, "en", t)).toBe("Mira_K and Tobi");
    expect(playerCaption(["Mira_K"], null, "en", t)).toBe("Mira_K");
  });

  it("says nothing without names and cleans every name", () => {
    expect(playerCaption([], 20, "en", t)).toBeNull();
    expect(playerCaption([`${S}c\u{202e}`, ""], 3, "en", t)).toBeNull();
    expect(playerCaption(["x".repeat(40)], 1, "en", t)).toBe("x".repeat(32));
  });
});
