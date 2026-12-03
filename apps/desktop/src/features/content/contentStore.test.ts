import { clearMocks } from "@tauri-apps/api/mocks";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { contentBackend, deferred, err, hit, item } from "@/test/contentBackend";
import { useContent } from "./contentStore";

const initial = useContent.getState();
beforeEach(() => useContent.setState(initial, true));
afterEach(() => clearMocks());

const s = () => useContent.getState();

describe("content store", () => {
  it("searches the chosen platform for the chosen instance, 20 at a time", async () => {
    const b = contentBackend();
    s().setInstance("mods");
    s().setText("sod");
    await s().search();
    expect(b.of("content_search")).toEqual([
      {
        instance: "mods",
        provider: "modrinth",
        query: { text: "sod", category: null, offset: 0, limit: 20 },
      },
    ]);
    expect(s().searches.modrinth?.status).toBe("ready");
    expect(s().searches.modrinth?.hits.map((h) => h.title)).toEqual(["Sodium", "Lithium"]);
  });

  it("CurseForge without a key is unavailable, not an error", async () => {
    contentBackend();
    s().setInstance("mods");
    s().setPlatform("curseForge");
    await s().search();
    expect(s().searches.curseForge?.status).toBe("unavailable");
  });

  it("an older answer never replaces a newer search", async () => {
    const b = contentBackend();
    const gate = deferred();
    const page = (id: string) => ({
      kind: "results" as const,
      page: { hits: [hit(id, id)], total: 1, offset: 0 },
    });
    b.search = (_p, q) =>
      q.text === "slow" ? gate.promise.then(() => page("Slow")) : page("Fast");
    s().setInstance("mods");
    s().setText("slow");
    const slow = s().search();
    s().setText("fast");
    await s().search();
    gate.resolve();
    await slow;
    expect(s().searches.modrinth?.hits.map((h) => h.title)).toEqual(["Fast"]);
  });

  it("a search that fails keeps its error and can be retried", async () => {
    const b = contentBackend();
    b.searchFails = err("offline");
    s().setInstance("mods");
    await s().search();
    expect(s().searches.modrinth?.status).toBe("error");
    expect(s().searches.modrinth?.error?.code).toBe("offline");
    b.searchFails = null;
    await s().search();
    expect(s().searches.modrinth?.status).toBe("ready");
  });

  it("load more asks from the end of the list and appends", async () => {
    const b = contentBackend();
    b.search = (_p, q) => ({
      kind: "results",
      page: { hits: [hit(`H${q.offset}`, `Hit ${q.offset}`)], total: 2, offset: q.offset },
    });
    s().setInstance("mods");
    await s().search();
    await s().loadMore();
    expect(b.of("content_search").map((a) => (a.query as { offset: number }).offset)).toEqual([
      0, 1,
    ]);
    expect(s().searches.modrinth?.hits.map((h) => h.id)).toEqual(["H0", "H1"]);
  });

  it("switching runs once per file at a time and reloads the list", async () => {
    const b = contentBackend();
    b.installed = [item("a.jar")];
    s().setInstance("mods");
    await s().loadInstalled();
    const one = s().setEnabled("a.jar", false);
    const two = s().setEnabled("a.jar", false);
    await Promise.all([one, two]);
    expect(b.count("content_set_enabled")).toBe(1);
    expect(s().installed.data?.[0].enabled).toBe(false);
    expect(s().toggling).toEqual([]);
  });

  it("a failed switch keeps the list and says why", async () => {
    const b = contentBackend();
    b.installed = [item("a.jar")];
    b.setEnabledFails = err("instanceRunning");
    s().setInstance("mods");
    await s().loadInstalled();
    await s().setEnabled("a.jar", false);
    expect(s().actionError?.code).toBe("instanceRunning");
    expect(s().installed.data?.[0].enabled).toBe(true);
  });

  it("checks updates, then applies all of them once and reports each failure", async () => {
    const b = contentBackend();
    b.candidates = [
      {
        fileName: "a.jar",
        provider: "modrinth",
        fromVersion: "1",
        toVersion: "2",
        toName: "A 2",
        toFileName: "a2.jar",
        size: 1,
      },
      {
        fileName: "b.jar",
        provider: "modrinth",
        fromVersion: "1",
        toVersion: "2",
        toName: "B 2",
        toFileName: "b2.jar",
        size: 1,
      },
    ];
    s().setInstance("mods");
    await s().checkUpdates();
    expect(s().updates.candidates).toHaveLength(2);
    const one = s().applyUpdates();
    const two = s().applyUpdates();
    await Promise.all([one, two]);
    expect(b.of("content_updates_apply")).toHaveLength(1);
    expect(b.of("content_updates_apply")[0].fileNames).toEqual(["a.jar", "b.jar"]);
    b.update().onmessage?.({ event: "started", data: { op: 7 } });
    b.update().onmessage?.({ event: "downloading", data: { count: 2 } });
    expect(s().updating).toMatchObject({ op: 7, phase: "downloading", count: 2 });
    b.update().onmessage?.({
      event: "updated",
      data: {
        results: [
          { fileName: "a.jar", error: null },
          { fileName: "b.jar", error: err("checksumMismatch") },
        ],
      },
    });
    expect(s().updating).toBeNull();
    expect(s().updateResult).toEqual({
      updated: 1,
      failed: [{ file: "b.jar", error: err("checksumMismatch") }],
    });
    expect(s().updates.status).toBe("idle");
  });

  it("cancelling an update run sends its operation id", async () => {
    const b = contentBackend();
    b.candidates = [
      {
        fileName: "a.jar",
        provider: "modrinth",
        fromVersion: "1",
        toVersion: "2",
        toName: "A 2",
        toFileName: "a2.jar",
        size: 1,
      },
    ];
    s().setInstance("mods");
    await s().checkUpdates();
    await s().applyUpdates();
    b.update().onmessage?.({ event: "started", data: { op: 3 } });
    await s().cancelUpdates();
    expect(b.of("content_cancel")).toEqual([{ op: 3 }]);
    b.update().onmessage?.({ event: "cancelled" });
    expect(s().updating).toBeNull();
  });

  it("another instance starts from nothing", async () => {
    const b = contentBackend();
    b.installed = [item("a.jar")];
    s().setInstance("mods");
    await s().loadInstalled();
    await s().search();
    s().setInstance("other");
    expect(s().installed.status).toBe("idle");
    expect(s().searches).toEqual({});
    expect(s().updates.status).toBe("idle");
  });
});
