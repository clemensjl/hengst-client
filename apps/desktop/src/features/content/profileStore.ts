import type { TFunction } from "i18next";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { PrereleaseDto } from "@/ipc/bindings/PrereleaseDto";
import type { ProfilePlanDto } from "@/ipc/bindings/ProfilePlanDto";
import type { SkippedSlotDto } from "@/ipc/bindings/SkippedSlotDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate } from "@/lib/bidi";
import { advance, RUNNING, type Running } from "./contentStore";

export type ProfileOutcome =
  { kind: "done" } | { kind: "failed"; error: ErrorDto } | { kind: "cancelled" };

/** One install plan, from the click to the event that ends its channel. */
function installOne(planId: string, onRunning: (r: Running) => void): Promise<ProfileOutcome> {
  return new Promise((resolve) => {
    let running = RUNNING;
    onRunning(running);
    api
      .contentInstall(planId, (e) => {
        if (e.event === "installed") resolve({ kind: "done" });
        else if (e.event === "failed") resolve({ kind: "failed", error: e.data.error });
        else if (e.event === "cancelled") resolve({ kind: "cancelled" });
        else {
          running = advance(running, e);
          onRunning(running);
        }
      })
      .catch((e: unknown) => resolve({ kind: "failed", error: errorOf(e) }));
  });
}

/**
 * Installs plans one after the other (the progress of the current one goes to `onRunning`); the
 * first that fails or is cancelled ends the run. `onRunning` is not reset at the end.
 */
export async function runPlans(
  planIds: string[],
  onRunning: (r: Running) => void,
): Promise<ProfileOutcome> {
  for (const id of planIds) {
    const outcome = await installOne(id, onRunning);
    if (outcome.kind !== "done") return outcome;
  }
  return { kind: "done" };
}

/**
 * Applies a resolved profile: installs its plans one after the other (the progress of the current
 * one goes to `onRunning`, `null` at the end), then keeps it as applied. The first plan that fails
 * or is cancelled ends the run; the profile is then not recorded.
 */
export async function runProfile(
  plan: ProfilePlanDto,
  onRunning: (r: Running | null) => void,
): Promise<ProfileOutcome> {
  try {
    const outcome = await runPlans(
      plan.plans.map((p) => p.planId),
      onRunning,
    );
    if (outcome.kind !== "done") return outcome;
    try {
      await api.profileRecord(plan.profilePlanId);
    } catch (e) {
      return { kind: "failed", error: errorOf(e) };
    }
    return { kind: "done" };
  } finally {
    onRunning(null);
  }
}

/**
 * The notes of a profile in plain lines (DESIGN.md 11.17): skipped slots grouped by reason (a
 * conflict per mod it is about), then the pre-release versions used. Names are isolated.
 */
export function noteLines(
  skipped: SkippedSlotDto[],
  prereleases: PrereleaseDto[],
  game: string,
  t: TFunction,
  lang: string,
): string[] {
  const list = (items: string[]) =>
    new Intl.ListFormat(lang, { type: "conjunction" }).format(items.map(isolate));
  const of = (kind: SkippedSlotDto["reason"]["kind"]) =>
    skipped.filter((s) => s.reason.kind === kind).map((s) => s.title);
  const lines: string[] = [];
  const missing = of("notAvailable");
  if (missing.length) lines.push(t("profile.skipped.notAvailable", { game, list: list(missing) }));
  const conflicts = new Map<string, string[]>();
  for (const s of skipped)
    if (s.reason.kind === "conflict")
      conflicts.set(s.reason.with, [...(conflicts.get(s.reason.with) ?? []), s.title]);
  for (const [mod, titles] of conflicts)
    lines.push(t("profile.skipped.conflict", { mod: isolate(mod), list: list(titles) }));
  const installed = of("installed");
  if (installed.length) lines.push(t("profile.skipped.installed", { list: list(installed) }));
  const blocked = of("blocked");
  if (blocked.length) lines.push(t("profile.skipped.blocked", { list: list(blocked) }));
  if (prereleases.length)
    lines.push(
      t("profile.prereleases", {
        list: list(prereleases.map((p) => `${p.title} ${p.version}`)),
      }),
    );
  return lines;
}
