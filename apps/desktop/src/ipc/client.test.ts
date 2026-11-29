import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { afterEach, describe, expect, it } from "vitest";
import type { LogBatch } from "./bindings/LogBatch";
import type { LoginEvent } from "./bindings/LoginEvent";
import type { PlayEvent } from "./bindings/PlayEvent";
import { api } from "./client";

afterEach(() => clearMocks());

describe("ipc client", () => {
  it("calls game_versions with camelCase args", async () => {
    let seen: [string, unknown] | undefined;
    mockIPC((cmd, args) => {
      seen = [cmd, args];
      return { versions: [], latestRelease: "1.21.11", latestSnapshot: "x", fromCache: false };
    });
    const filter = { release: true, snapshot: false, beta: false, alpha: false };
    await api.gameVersions(filter);
    expect(seen).toEqual(["game_versions", { filter }]);
  });

  it("sends content commands ids and checked values only, never a URL or a path", async () => {
    const seen: [string, unknown][] = [];
    mockIPC((cmd, args) => {
      seen.push([cmd, args]);
      return cmd === "content_search" ? { kind: "unavailable" } : 1;
    });
    const query = { text: "sodium", category: null, offset: 0, limit: 20 };
    await expect(api.contentSearch("9.9-fabric", "curseForge", query)).resolves.toEqual({
      kind: "unavailable",
    });
    await api.contentInstall("p1", () => undefined);
    await api.contentUpdatesApply("9.9-fabric", ["a.jar"], () => undefined);
    await api.openUrl({ projectPage: { provider: "modrinth", slug: "sodium" } });
    expect(seen[0]).toEqual([
      "content_search",
      { instance: "9.9-fabric", provider: "curseForge", query },
    ]);
    expect(seen[1][0]).toBe("content_install");
    expect(seen[1][1]).toMatchObject({ planId: "p1" });
    expect(seen[2][1]).toMatchObject({ instance: "9.9-fabric", fileNames: ["a.jar"] });
    expect(seen[3]).toEqual([
      "open_url",
      { target: { projectPage: { provider: "modrinth", slug: "sodium" } } },
    ]);
  });

  it("opens a page by target name only, never by URL", async () => {
    let seen: [string, unknown] | undefined;
    mockIPC((cmd, args) => {
      seen = [cmd, args];
    });
    await api.openUrl("buildHelp");
    expect(seen).toEqual(["open_url", { target: "buildHelp" }]);
  });

  it("turns a rejected ErrorDto into IpcError", async () => {
    mockIPC(() => {
      throw { code: "network", params: {}, action: { kind: "retry" }, detail: "x" };
    });
    await expect(api.appInfo()).rejects.toMatchObject({ dto: { code: "network" } });
  });

  it("wraps a non-DTO rejection as internal", async () => {
    mockIPC(() => {
      throw "boom";
    });
    await expect(api.appInfo()).rejects.toMatchObject({
      dto: { code: "internal", params: {}, action: null, detail: "boom" },
    });
  });

  it("a non-DTO rejection reaches the detail bounded and without tokens, queries or user folders", async () => {
    const text =
      "failed GET https://api.example/v1?access_token=SECRET-1&state=Q with Authorization: Bearer SECRET-2; " +
      "bearer SECRET-3.abc at C:\\Users\\someone\\AppData\\x.json: denied; share \\\\fileserver\\share\\someone\\y " +
      "x".repeat(5000);
    mockIPC(() => {
      throw new Error(text);
    });
    const detail = await api.appInfo().then(
      () => "",
      (e: { dto: { detail: string } }) => e.dto.detail,
    );
    for (const banned of ["SECRET", "state=Q", "someone", "Users", "fileserver"]) {
      expect(detail).not.toContain(banned);
    }
    expect(detail).toContain("https://api.example/v1");
    // A long text without a path is cut.
    mockIPC(() => {
      throw "y".repeat(5000);
    });
    const long = await api.appInfo().then(
      () => "",
      (e: { dto: { detail: string } }) => e.dto.detail,
    );
    expect(long.length).toBeLessThanOrEqual(1000);
    expect(long.startsWith("yyyy")).toBe(true);
  });

  it.each([
    [
      "could not read C:\\Users\\O'Brien\\AppData\\settings.json: access denied",
      "could not read ...\\settings.json: access denied",
    ],
    [
      "could not read 'C:\\Users\\O'Brien\\AppData\\settings.json': access denied",
      "could not read '...\\settings.json': access denied",
    ],
    [
      'could not read "C:\\Users\\O\'Brien\\AppData\\settings.json": access denied',
      'could not read "...\\settings.json": access denied',
    ],
    ["open \\\\fileserver\\share\\O'Brien\\t2", "open ...\\t2"],
    // An apostrophe followed by a letter stays in the path, one followed by a space ends a quoted one.
    [
      "could not read C:\\Users\\someone\\world's end: access denied",
      "could not read ...\\world's end: access denied",
    ],
    ["could not read 'C:\\Users\\someone\\world' and more", "could not read '...\\world' and more"],
  ])("an apostrophe in a user name does not end the path: %s", async (text, want) => {
    mockIPC(() => {
      throw text;
    });
    const detail = await api.appInfo().then(
      () => "",
      (e: { dto: { detail: string } }) => e.dto.detail,
    );
    expect(detail).toBe(want);
  });

  it("loginStart passes the method, the language and the channel, no texts, and returns the op", async () => {
    let seen: [string, string[]] | undefined;
    mockIPC((cmd, args) => {
      const a = args as { channel: { onmessage?: (e: LoginEvent) => void } };
      seen = [cmd, Object.keys(a)];
      a.channel.onmessage?.({ event: "started", data: { op: 7 } });
      return 7;
    });
    const events: LoginEvent[] = [];
    const op = await api.loginStart("browser", "de", (e) => events.push(e));
    expect(seen).toEqual(["login_start", ["method", "language", "channel"]]);
    expect(op).toBe(7);
    expect(events[0]).toEqual({ event: "started", data: { op: 7 } });
  });

  it("accounts commands use camelCase args", async () => {
    const seen: [string, unknown][] = [];
    mockIPC((cmd, args) => {
      seen.push([cmd, args]);
      return cmd === "login_cancel" ? true : undefined;
    });
    await api.accountSelect("abc");
    await api.accountRemove("abc");
    expect(await api.loginCancel(3)).toBe(true);
    await api.loginReopenBrowser(3);
    await api.accountsList();
    expect(seen).toEqual([
      ["account_select", { id: "abc" }],
      ["account_remove", { id: "abc" }],
      ["login_cancel", { op: 3 }],
      ["login_reopen_browser", { op: 3 }],
      ["accounts_list", {}],
    ]);
  });

  it("a failed sign-in command rejects with the typed error", async () => {
    mockIPC(() => {
      throw { code: "invalidInput", params: { field: "op" }, action: null, detail: "x" };
    });
    await expect(api.loginStart("deviceCode", "en", () => {})).rejects.toMatchObject({
      dto: { code: "invalidInput" },
    });
  });

  it("instance commands use camelCase args and send only slugs, ids and targets", async () => {
    const seen: [string, unknown][] = [];
    mockIPC((cmd, args) => {
      seen.push([cmd, args]);
      return cmd === "loader_kinds" || cmd === "instances_list" ? [] : undefined;
    });
    await api.loaderKinds();
    await api.loaderVersions("legacy-fabric", "1.8.9");
    await api.instancesList();
    const req = {
      name: "1.8.9 Legacy Fabric",
      game: "1.8.9",
      loader: { kind: "legacy-fabric", version: "0.15.1" },
    } as const;
    await api.instanceCreate(req);
    await api.instanceSelect("1.8.9");
    await api.instanceDelete("1.8.9");
    await api.openLocation({ kind: "instance", id: "1.8.9" });
    await api.openLocation({ kind: "dataDir" });
    expect(seen).toEqual([
      ["loader_kinds", {}],
      ["loader_versions", { kind: "legacy-fabric", game: "1.8.9" }],
      ["instances_list", {}],
      ["instance_create", { req }],
      ["instance_select", { id: "1.8.9" }],
      ["instance_delete", { id: "1.8.9" }],
      ["open_location", { target: { kind: "instance", id: "1.8.9" } }],
      ["open_location", { target: { kind: "dataDir" } }],
    ]);
  });

  it("play sends only the instance id and the channel and returns the op", async () => {
    const seen: [string, unknown][] = [];
    mockIPC((cmd, args) => {
      if (cmd === "play") {
        const a = args as { channel: { onmessage?: (e: PlayEvent) => void } };
        seen.push([cmd, Object.keys(a)]);
        a.channel.onmessage?.({ event: "preparing", data: { op: 4 } });
        return 4;
      }
      seen.push([cmd, args]);
      if (cmd === "game_stop") return "noWindow";
      if (cmd === "game_state") return { state: "idle", data: { lastExit: null } };
      return true;
    });
    const events: PlayEvent[] = [];
    expect(await api.play("9.9", (e) => events.push(e))).toBe(4);
    expect(events).toEqual([{ event: "preparing", data: { op: 4 } }]);
    expect(await api.playCancel(4)).toBe(true);
    expect(await api.gameStop()).toBe("noWindow");
    expect(await api.gameForceStop()).toBe(true);
    expect(await api.gameState()).toEqual({ state: "idle", data: { lastExit: null } });
    expect(await api.appQuit()).toBe(true);
    expect(seen).toEqual([
      ["play", ["instanceId", "channel"]],
      ["play_cancel", { op: 4 }],
      ["game_stop", {}],
      ["game_force_stop", {}],
      ["game_state", {}],
      ["app_quit", {}],
    ]);
  });

  it("the log client sends run ids, seqs and the filter and acknowledges batches with lines", async () => {
    const seen: [string, unknown][] = [];
    const line = {
      seq: 1,
      time: null,
      level: null,
      thread: null,
      message: "hello",
      stream: "stdout",
      cut: false,
      part: 0,
      more: false,
    } as const;
    mockIPC((cmd, args) => {
      if (cmd === "log_attach") {
        const a = args as { channel: { onmessage?: (b: LogBatch) => void } };
        seen.push([cmd, Object.keys(a)]);
        a.channel.onmessage?.({ ack: 77, runId: 2, dropped: 0, lines: [line], end: null });
        a.channel.onmessage?.({ ack: 0, runId: 2, dropped: 0, lines: [], end: "complete" });
        return null;
      }
      seen.push([cmd, args]);
      if (cmd === "log_runs") return [];
      if (cmd === "log_copy") return { text: "hello\n", lines: 1, omitted: 0 };
      return null;
    });
    const batches: LogBatch[] = [];
    expect(await api.logRuns()).toEqual([]);
    await api.logAttach(2, 0, (b) => batches.push(b));
    expect(batches.map((b) => b.end)).toEqual([null, "complete"]);
    await api.logDetach();
    const filter = { error: true, warning: true, info: true, debug: false, other: true, text: "" };
    expect(await api.logCopy(2, filter)).toEqual({ text: "hello\n", lines: 1, omitted: 0 });
    expect(seen).toEqual([
      ["log_runs", {}],
      ["log_attach", ["runId", "sinceSeq", "channel"]],
      ["log_ack", { ack: 77 }],
      ["log_detach", {}],
      ["log_copy", { runId: 2, filter }],
    ]);
  });

  it("a Recycle Bin failure rejects with the typed error and its id", async () => {
    mockIPC(() => {
      throw { code: "recycleBinFailed", params: { id: "9.9" }, action: null, detail: "x" };
    });
    await expect(api.instanceDelete("9.9")).rejects.toMatchObject({
      dto: { code: "recycleBinFailed", params: { id: "9.9" } },
    });
  });
});
