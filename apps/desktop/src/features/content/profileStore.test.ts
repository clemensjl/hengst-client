import { clearMocks } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import i18n from "i18next";
import { initI18n } from "@/i18n";
import type { ProfilePlanDto } from "@/ipc/bindings/ProfilePlanDto";
import { contentBackend, err } from "@/test/contentBackend";
import type { Running } from "./contentStore";
import { noteLines, runProfile } from "./profileStore";

beforeEach(() => initI18n("en", "en-US"));
afterEach(() => clearMocks());

const plan = (extra: Partial<ProfilePlanDto> = {}): ProfilePlanDto => ({
  profilePlanId: "pp1",
  instance: "mods",
  profile: "maxFps",
  range: "1.21.x",
  plans: [
    { planId: "a", instance: "mods", files: [], totalBytes: 0 },
    { planId: "b", instance: "mods", files: [], totalBytes: 0 },
  ],
  skipped: [],
  prereleases: [],
  ...extra,
});

const tick = () => new Promise((r) => setTimeout(r, 0));

describe("runProfile", () => {
  it("installs every plan in order, then records the profile", async () => {
    const b = contentBackend();
    const seen: (Running | null)[] = [];
    const done = runProfile(plan(), (r) => seen.push(r));
    await tick();
    expect(b.of("content_install").map((a) => a.planId)).toEqual(["a"]);
    b.install().onmessage?.({ event: "started", data: { op: 7 } });
    b.install().onmessage?.({ event: "installed", data: { files: [] } });
    await tick();
    expect(b.of("content_install").map((a) => a.planId)).toEqual(["a", "b"]);
    expect(b.count("profile_record")).toBe(0);
    b.install().onmessage?.({ event: "installed", data: { files: [] } });
    expect(await done).toEqual({ kind: "done" });
    expect(b.of("profile_record")).toEqual([{ profilePlanId: "pp1" }]);
    expect(seen).toContainEqual(expect.objectContaining({ op: 7 }));
    expect(seen[seen.length - 1]).toBeNull();
  });

  it("an empty plan only records", async () => {
    const b = contentBackend();
    expect(await runProfile(plan({ plans: [] }), () => {})).toEqual({ kind: "done" });
    expect(b.count("content_install")).toBe(0);
    expect(b.count("profile_record")).toBe(1);
  });

  it("stops at a failed plan and records nothing", async () => {
    const b = contentBackend();
    const done = runProfile(plan(), () => {});
    await tick();
    b.install().onmessage?.({ event: "failed", data: { error: err("offline") } });
    expect(await done).toEqual({ kind: "failed", error: err("offline") });
    expect(b.count("content_install")).toBe(1);
    expect(b.count("profile_record")).toBe(0);
  });

  it("a refused start and a refused record are failures", async () => {
    const b = contentBackend();
    b.installFails = err("instanceRunning");
    expect(await runProfile(plan(), () => {})).toEqual({
      kind: "failed",
      error: err("instanceRunning"),
    });
    b.installFails = null;
    b.recordFails = err("internal");
    expect(await runProfile(plan({ plans: [] }), () => {})).toEqual({
      kind: "failed",
      error: err("internal"),
    });
  });

  it("a cancelled plan ends the run", async () => {
    const b = contentBackend();
    const done = runProfile(plan(), () => {});
    await tick();
    b.install().onmessage?.({ event: "cancelled" });
    expect(await done).toEqual({ kind: "cancelled" });
    expect(b.count("profile_record")).toBe(0);
  });
});

describe("noteLines", () => {
  const t = i18n.t.bind(i18n);
  it("groups skipped slots by reason and names pre-releases", () => {
    const lines = noteLines(
      [
        { slot: "a", title: "Sodium", reason: { kind: "notAvailable" } },
        { slot: "b", title: "Lithium", reason: { kind: "notAvailable" } },
        { slot: "c", title: "Starlight", reason: { kind: "conflict", with: "Phosphor" } },
        { slot: "d", title: "Krypton", reason: { kind: "installed" } },
        { slot: "e", title: "Patcher", reason: { kind: "blocked" } },
      ],
      [{ slot: "f", title: "More Culling", version: "1.0-beta.2", versionType: "beta" }],
      "1.21.11",
      t,
      "en",
    );
    expect(lines.map((l) => l.replace(/[⁦-⁩]/g, ""))).toEqual([
      "Not available for 1.21.11: Sodium and Lithium",
      "Left out because of Phosphor: Starlight",
      "Already installed: Krypton",
      "Only available on the provider's website: Patcher",
      "Pre-release versions used: More Culling 1.0-beta.2",
    ]);
  });

  it("is empty without notes", () => {
    expect(noteLines([], [], "1.21.11", t, "en")).toEqual([]);
  });
});
