import type { TFunction } from "i18next";
import type { InstalledItemDto } from "@/ipc/bindings/InstalledItemDto";
import { isolate, stripBidi } from "@/lib/bidi";
import { useApp } from "@/stores/app";

/** The id of the line that says why nothing can be changed (`aria-describedby` of every control). */
export const LOCK_REASON_ID = "content-lock-reason";

/** DESIGN.md 3.3: "1,5 MB" / "1.5 MB", a non-breaking space before the unit. */
export function formatBytes(bytes: number, lang: string): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const number = new Intl.NumberFormat(lang, {
    maximumFractionDigits: unit === 0 ? 0 : 1,
  }).format(value);
  return `${number} ${units[unit]}`;
}

/** Where an installed file came from (DESIGN.md 11.13). */
export function originText(item: InstalledItemDto, t: TFunction): string {
  if (item.origin === "manual" || !item.provider) return t("content.installed.origin.manual");
  return t(`content.installed.origin.${item.provider}`);
}

/**
 * The name of a mod as plain text: its title from the platform, else the file name. Isolated
 * (bidi controls dropped), so a title cannot reorder the text around it.
 */
export function modName(item: Pick<InstalledItemDto, "title" | "fileName">): string {
  return isolate(item.title ?? item.fileName);
}

/** The same name for an accessible name (`aria-label`): no bidi controls, no isolate marks. */
export function plainName(item: Pick<InstalledItemDto, "title" | "fileName">): string {
  return stripBidi(item.title ?? item.fileName);
}

export type Lock = "quitting" | "running";

/**
 * Why the mods of the instance `id` cannot be changed right now, or `null`: the app is closing
 * or quitting (the quit dialog is open), or the instance's game is prepared or runs in this app.
 * A game of another session is refused by the backend (`instanceRunning`).
 */
export function useLock(id: string | null): Lock | null {
  const active = useApp((s) => s.activeInstance);
  const quitting = useApp((s) => s.quitAsked !== null);
  if (quitting) return "quitting";
  if (id !== null && active === id) return "running";
  return null;
}

/** The visible reason of a lock (DESIGN.md 10.0), with the instance's name isolated. */
export function lockText(lock: Lock, name: string, t: TFunction): string {
  return lock === "quitting"
    ? t("content.locked.quitting")
    : t("content.locked.running", { name: isolate(name) });
}
