import { spawn, spawnSync, type ChildProcess } from "node:child_process";
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  realpathSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { runPowerShell } from "./guard.ts";
import { singleByRole } from "./roles.ts";
import { storedZip } from "./zip.ts";

/** The cargo workspace root (where cargo is run from). */
const WORKSPACE = resolve(import.meta.dirname, "../../../..");

/**
 * Where cargo put the debug binaries: `CARGO_TARGET_DIR` when it is set, else the workspace's
 * `target/`. A relative `CARGO_TARGET_DIR` counts from the workspace root, where cargo is run,
 * not from the folder `pnpm` runs in.
 */
export function targetDebugDir(env: Record<string, string | undefined> = process.env): string {
  const dir = env.CARGO_TARGET_DIR?.trim();
  return resolve(WORKSPACE, dir || "target", "debug");
}

/** The workspace's debug binaries: `pnpm e2e` does not build them. */
const TARGET = targetDebugDir();
export const APP_EXE = join(TARGET, "hengst-desktop.exe");
export const MOCK_EXE = join(TARGET, "hengst-mock.exe");
/** The test kit's stand-in for java.exe (`cargo build -p hengst-testkit --bins`). */
export const FAKE_JAVA_EXE = join(TARGET, "fake-java.exe");

/** What a spec file needs before its app starts. */
export interface SpecSetup {
  /** `HENGST_MOCK_SCENARIO` of its `hengst-mock` (names in `AuthScenario::from_name`). */
  scenario: string;
  /** `HENGST_MOCK_MOJANG_DELAY_MS`: every Mojang answer waits this long (a slow preparation). */
  mojangDelayMs?: number;
  /** Writes extra files into the fresh data folder before the app starts. */
  seed?: (home: string) => void;
  /** `HENGST_MOCK_COMPANION`: the mock lists 1.21.11 and serves the Hengst mod's jar. */
  companion?: boolean;
}

/** The instance the game specs play: version 9.9 of the mock, no loader. */
export const GAME_ID = "e2e-game";
export const GAME_NAME = "E2E Game";

export interface GameSeed {
  /** The development account is chosen (no sign-in needed, its token is "0"). */
  devAccount: boolean;
  /** "Minimize to the notification area when the game starts" (the app's default is on). */
  minimizeOnLaunch?: boolean;
  /** The stored Java path; default: a copy of fake-java as `<home>/jdk/bin/java.exe`. */
  java?: string;
}

/**
 * A data folder that can play: the instance `e2e-game` (9.9, selected) and fake-java as the Java
 * of the settings. What fake-java does is the instance's `fake-java.txt` (`setScript`). The copy
 * is named java.exe because the app accepts no other file name for Java.
 */
export function seedGame(seed: GameSeed): (home: string) => void {
  return (home) => {
    let java = seed.java;
    if (java === undefined) {
      const bin = join(home, "jdk", "bin");
      mkdirSync(bin, { recursive: true });
      java = join(bin, "java.exe");
      copyFileSync(FAKE_JAVA_EXE, java);
    }
    writeFileSync(
      join(home, "settings.json"),
      JSON.stringify({
        format: 1,
        language: "en",
        theme: "light",
        javaOverride: java,
        devAccount: seed.devAccount,
        minimizeOnLaunch: seed.minimizeOnLaunch ?? false,
        selectedInstance: GAME_ID,
      }),
    );
    const dir = join(home, "instances", GAME_ID);
    mkdirSync(dir, { recursive: true });
    writeFileSync(
      join(dir, "instance.json"),
      JSON.stringify({ format: 1, name: GAME_NAME, game: "9.9", loader: null, createdAt: 1 }),
    );
  };
}

/** The game folder of `e2e-game` in this spec file's data folder (fake-java's working folder). */
export const gameDir = () => join(process.env.HENGST_E2E_HOME!, "instances", GAME_ID);

/** What fake-java does at its next start (commands in `fake-java.rs`). */
export function setScript(lines: string[]) {
  writeFileSync(join(gameDir(), "fake-java.txt"), lines.join("\n") + "\n");
}

/** Creates `name` in the game folder: a running `wait <name>` goes on. */
export function touchGameFile(name: string) {
  writeFileSync(join(gameDir(), name), "");
}

/**
 * Asks the e2e build for what WebDriver cannot do (`e2e_hook.rs`): `close` (the window's close
 * request) or a tray menu item. Written through a rename, so the app never reads half a file.
 */
export function appRequest(request: "close" | "tray-open" | "tray-stop" | "tray-quit") {
  const home = process.env.HENGST_E2E_HOME!;
  const tmp = join(home, "e2e-request.tmp");
  writeFileSync(tmp, request);
  renameSync(tmp, join(home, "e2e-request.txt"));
}

/**
 * An instance saved by a newer build of the app ("Newer format", never deletable here) and an
 * unreadable one ("Unreadable", deletable).
 */
function seedTooNewInstance(home: string) {
  const write = (id: string, text: string) => {
    const dir = join(home, "instances", id);
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, "instance.json"), text);
  };
  write("from-the-future", JSON.stringify({ format: 99, name: "From the future" }));
  write("damaged", "{ not json");
}

/** The instance the content spec works on: 9.9 with Fabric, the mock's mods fit it. */
export const MODS_ID = "e2e-mods";
export const MODS_NAME = "E2E Mods";

function seedModsInstance(home: string) {
  writeFileSync(
    join(home, "settings.json"),
    JSON.stringify({ format: 1, language: "en", theme: "light", selectedInstance: MODS_ID }),
  );
  const dir = join(home, "instances", MODS_ID);
  mkdirSync(dir, { recursive: true });
  writeFileSync(
    join(dir, "instance.json"),
    JSON.stringify({
      format: 1,
      name: MODS_NAME,
      game: "9.9",
      loader: { kind: "fabric", version: "0.99.0" },
      createdAt: 1,
    }),
  );
}

/**
 * The profile spec: "E2E Mods" and the profile catalogue of `e2e/fixtures/e2e-profiles.json`
 * (Mock Sodium for 9.9 with Fabric, and a Max FPS slot with no project), which an `e2e` build
 * reads from `<home>/e2e-profiles.json` instead of the shipped one.
 */
function seedProfiles(home: string) {
  seedModsInstance(home);
  copyFileSync(
    resolve(import.meta.dirname, "../fixtures/e2e-profiles.json"),
    join(home, "e2e-profiles.json"),
  );
}

/**
 * The companion spec: the Hengst mod manifest of `e2e/fixtures/e2e-companion.json` (1.21.11 with
 * Fabric, the jar on the mock), which an `e2e` build reads from `<home>/e2e-companion.json`.
 */
function seedCompanion(home: string) {
  copyFileSync(
    resolve(import.meta.dirname, "../fixtures/e2e-companion.json"),
    join(home, "e2e-companion.json"),
  );
}

/** The instance the bench spec measures: 1.21.11 with Fabric 0.99.0 (the mock's companion pair). */
export const BENCH_ID = "e2e-bench-source";
export const BENCH_NAME = "E2E Measured";

/**
 * The bench spec: the game seed (fake-java as Java, the development account), the companion
 * manifest, and "E2E Measured" selected. The measurement makes its own benchmark instances; the
 * spec writes fake-java's script into them once they appear.
 */
function seedBench(home: string) {
  seedGame({ devAccount: true })(home);
  seedCompanion(home);
  const settings = JSON.parse(readFileSync(join(home, "settings.json"), "utf8")) as object;
  writeFileSync(
    join(home, "settings.json"),
    JSON.stringify({ ...settings, selectedInstance: BENCH_ID }),
  );
  const dir = join(home, "instances", BENCH_ID);
  mkdirSync(dir, { recursive: true });
  writeFileSync(
    join(dir, "instance.json"),
    JSON.stringify({
      format: 1,
      name: BENCH_NAME,
      game: "1.21.11",
      loader: { kind: "fabric", version: "0.99.0" },
      createdAt: 1,
    }),
  );
}

/** The `.mrpack` of the pack spec, in the data folder, and the pick file that stands in for the dialog. */
export const PACK_FILE = "e2e-pack.mrpack";
export const PACK_NAME = "E2E Pack";

function seedPack(home: string) {
  seedGame({ devAccount: true })(home);
  const index = {
    formatVersion: 1,
    game: "minecraft",
    versionId: "1.0.0",
    name: PACK_NAME,
    files: [],
    dependencies: { minecraft: "9.9" },
  };
  writeFileSync(
    join(home, PACK_FILE),
    storedZip({
      "modrinth.index.json": JSON.stringify(index),
      "overrides/config/e2e.txt": "from the pack",
      // A jar without platform origin: the preview warns about it.
      "overrides/mods/extra.jar": "not a real jar",
      // What fake-java does when the imported instance starts: wait until the spec says stop.
      "overrides/fake-java.txt": "out PACK GAME RUNNING\nwait release-pack\n",
    }),
  );
}

/** Points the next "Import modpack" at the spec's pack (`e2e_hook.rs` reads and removes it). */
export function pickPack() {
  const home = process.env.HENGST_E2E_HOME!;
  const tmp = join(home, "e2e-pick.tmp");
  writeFileSync(tmp, join(home, PACK_FILE));
  renameSync(tmp, join(home, "e2e-pick.txt"));
}

/** The crash report the crash spec finds in `e2e-game` (a Fabric missing-dependency crash). */
export const CRASH_REPORT = "crash-2026-12-06_14.05.11-client.txt";

/**
 * The crash spec: the game seed plus a crash report and a game log in the instance folder, as the
 * game leaves them after a crash (fake-java writes no files itself).
 */
function seedCrash(home: string) {
  seedGame({ devAccount: true })(home);
  const dir = join(home, "instances", GAME_ID);
  mkdirSync(join(dir, "crash-reports"), { recursive: true });
  mkdirSync(join(dir, "logs"), { recursive: true });
  writeFileSync(
    join(dir, "crash-reports", CRASH_REPORT),
    [
      "---- Minecraft Crash Report ----",
      "Description: Mod resolution failed",
      "",
      "net.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible with the game or each other!",
      "A potential solution has been determined, this may resolve your problem:",
      "\t - Install fabric-api, any version.",
    ].join("\n"),
  );
  writeFileSync(
    join(dir, "logs", "latest.log"),
    "[main/INFO]: Loading the game\n[main/ERROR]: Incompatible mods found\n",
  );
}

/** The Prism Launcher instance of the import spec, outside the data folder (which is refused). */
export const PRISM_NAME = "E2E Prism";
export const prismDir = (home: string) => `${home}-prism`;

/**
 * The import spec: the game seed plus, next to the data folder, a Prism Launcher instance as
 * Prism leaves it (9.9 without a loader, JVM arguments, an account file and a log).
 */
function seedPrism(home: string) {
  seedGame({ devAccount: true })(home);
  const dir = prismDir(home);
  mkdirSync(join(dir, "minecraft", "config"), { recursive: true });
  mkdirSync(join(dir, "minecraft", "logs"), { recursive: true });
  writeFileSync(
    join(dir, "instance.cfg"),
    `name=${PRISM_NAME}\nJvmArgs=-Dfoo=bar\nOverrideMemory=true\nMaxMemAlloc=3072\n`,
  );
  writeFileSync(
    join(dir, "mmc-pack.json"),
    JSON.stringify({ components: [{ uid: "net.minecraft", version: "9.9" }] }),
  );
  writeFileSync(join(dir, "minecraft", "config", "e2e.txt"), "from prism");
  writeFileSync(join(dir, "minecraft", "launcher_accounts.json"), "{}");
  writeFileSync(join(dir, "minecraft", "logs", "latest.log"), "log\n");
}

/** Points the next file dialog (open or save) at `path` (`e2e_hook.rs` reads and removes it). */
export function pickPath(path: string) {
  const home = process.env.HENGST_E2E_HOME!;
  const tmp = join(home, "e2e-pick.tmp");
  writeFileSync(tmp, path);
  renameSync(tmp, join(home, "e2e-pick.txt"));
}

/** Per spec file; files not named here run against the `ok` scenario. */
const SETUPS: Record<string, SpecSetup> = {
  // Every sign-in answer waits a second: the code view and "Signing in…" stay long enough to act on.
  "accounts.e2e.ts": { scenario: "slow:1000" },
  "sign-in-not-approved.e2e.ts": { scenario: "not-approved" },
  "sign-in-declined.e2e.ts": { scenario: "declined" },
  "instances.e2e.ts": { scenario: "ok" },
  "instances-too-new.e2e.ts": { scenario: "ok", seed: seedTooNewInstance },
  "content.e2e.ts": { scenario: "ok", seed: seedModsInstance },
  "profile.e2e.ts": { scenario: "ok", seed: seedProfiles },
  "pack.e2e.ts": { scenario: "ok", seed: seedPack },
  "import.e2e.ts": { scenario: "ok", seed: seedPrism },
  "companion.e2e.ts": { scenario: "ok", seed: seedCompanion, companion: true },
  "bench.e2e.ts": { scenario: "ok", seed: seedBench, companion: true },
  // Signs in E2EPlayer (a Microsoft account, so the token in the game's arguments is a real
  // secret to look for); every Mojang answer waits, so the preparation can be watched and cancelled.
  "play.e2e.ts": { scenario: "ok", mojangDelayMs: 400, seed: seedGame({ devAccount: false }) },
  "log.e2e.ts": { scenario: "ok", seed: seedGame({ devAccount: true }) },
  "tray.e2e.ts": { scenario: "ok", seed: seedGame({ devAccount: true, minimizeOnLaunch: true }) },
  "run-lock.e2e.ts": { scenario: "ok", seed: seedGame({ devAccount: true }) },
  "backups.e2e.ts": { scenario: "ok", seed: seedGame({ devAccount: true }) },
  "crash.e2e.ts": { scenario: "ok", seed: seedCrash },
  "servers.e2e.ts": { scenario: "ok", seed: seedGame({ devAccount: true }) },
  // Performance settings: a start with the graphics switch on (written to the e2e file store).
  "settings-perf.e2e.ts": { scenario: "ok", seed: seedGame({ devAccount: true }) },
  // A stored Java path on a network share: refused before any file-system call.
  "settings-java.e2e.ts": {
    scenario: "ok",
    seed: seedGame({ devAccount: true, java: "\\\\192.0.2.1\\share\\java.exe" }),
  },
};

export function setupFor(specPath: string): SpecSetup {
  return SETUPS[basename(specPath)] ?? { scenario: "ok" };
}

/**
 * A fresh data folder in the temp directory with English and the light theme. The app is only
 * ever started on such a folder, never on the user's own.
 */
export function makeHome(seed?: (home: string) => void): string {
  const home = mkdtempSync(join(tmpdir(), "hengst-e2e-"));
  writeFileSync(
    join(home, "settings.json"),
    JSON.stringify({ format: 1, language: "en", theme: "light" }),
  );
  seed?.(home);
  return home;
}

export function removeHome(home: string) {
  try {
    rmSync(home, { recursive: true, force: true, maxRetries: 5, retryDelay: 500 });
  } catch (e) {
    console.warn(`could not remove the e2e data folder ${home}: ${String(e)}`);
  }
}

export interface Mock {
  url: string;
  process: ChildProcess;
}

/** Starts `hengst-mock` and waits for its first line `{"url": ...}`. */
export async function startMock(
  scenario: string,
  mojangDelayMs = 0,
  companion = false,
): Promise<Mock> {
  const child = spawn(MOCK_EXE, [], {
    env: {
      ...process.env,
      HENGST_MOCK_SCENARIO: scenario,
      HENGST_MOCK_MOJANG_DELAY_MS: String(mojangDelayMs),
      HENGST_MOCK_COMPANION: companion ? "1" : "0",
    },
    stdio: ["pipe", "pipe", "inherit"],
    windowsHide: true,
  });
  const lines = createInterface({ input: child.stdout! });
  try {
    const url = await new Promise<string>((resolveUrl, reject) => {
      const timer = setTimeout(
        () => reject(new Error("hengst-mock did not start in 10 s")),
        10_000,
      );
      const fail = (e: Error) => {
        clearTimeout(timer);
        reject(e);
      };
      child.once("error", fail);
      child.once("exit", (code) => fail(new Error(`hengst-mock exited with ${code}`)));
      lines.once("line", (line) => {
        clearTimeout(timer);
        try {
          resolveUrl((JSON.parse(line) as { url: string }).url);
        } catch {
          reject(new Error("hengst-mock's first line is not its address"));
        }
      });
    });
    return { url, process: child };
  } catch (e) {
    // Never leave a mock behind that nobody stops.
    if (child.exitCode === null && child.signalCode === null) child.kill();
    throw e;
  }
}

/** Closing stdin ends the mock; the PID it was started with is the fallback. */
export async function stopMock(mock: Mock) {
  const child = mock.process;
  if (child.exitCode !== null || child.signalCode !== null) return;
  const exited = new Promise<void>((done) => child.once("exit", () => done()));
  child.stdin?.end();
  const timeout = new Promise<"timeout">((done) => setTimeout(() => done("timeout"), 5_000));
  if ((await Promise.race([exited, timeout])) === "timeout") child.kill();
}

/**
 * The open modal dialog: the `dialog` with a name (the version picker's popup is a nameless
 * `dialog` too), or the `alertdialog`.
 */
export const dialog = () => $('[role="dialog"][aria-labelledby]');
export const alertDialog = () => $('[role="alertdialog"]');

/**
 * The accessible name of the open dialog (its `aria-labelledby` title); "" without one. Names in a
 * title are wrapped in bidi isolates (`lib/bidi.ts` `isolate`); those are dropped here, so specs
 * compare the plain text.
 */
export function dialogName(): Promise<string> {
  return browser.execute(() => {
    const el = document.querySelector('[role="dialog"][aria-labelledby], [role="alertdialog"]');
    const ids = el?.getAttribute("aria-labelledby") ?? "";
    return ids
      .split(/\s+/)
      .map((id) => (document.getElementById(id)?.textContent ?? "").trim())
      .join(" ")
      .replace(/[⁦-⁩]/g, "")
      .trim();
  });
}

/**
 * The name of the focused element as a screen reader would start to compute it: `aria-label`,
 * else the `aria-labelledby` texts, else its label, else its text.
 */
export function focusedName(): Promise<string> {
  return browser.execute(() => {
    const el = document.activeElement as HTMLElement | null;
    if (!el || el === document.body) return "";
    const text = (node: Element | null) => (node?.textContent ?? "").replace(/\s+/g, " ").trim();
    const label = el.getAttribute("aria-label");
    if (label) return label;
    const ids = el.getAttribute("aria-labelledby");
    if (ids) {
      return ids
        .split(/\s+/)
        .map((id) => text(document.getElementById(id)))
        .join(" ");
    }
    if (el.id) {
      const forLabel = document.querySelector(`label[for="${el.id}"]`);
      if (forLabel) return text(forLabel);
    }
    const wrapping = el.closest("label");
    return wrapping ? text(wrapping) : text(el);
  });
}

/**
 * The single displayed element with this role and accessible name (`singleByRole`), waited for;
 * with `within` only inside the first element that CSS selector matches. `interval` is the poll
 * interval in ms (WebdriverIO's default otherwise), short where a click must follow a change fast.
 */
export async function byRole(
  role: string,
  name: string,
  timeout?: number,
  within?: string,
  interval?: number,
): Promise<WebdriverIO.Element> {
  let found: unknown = null;
  await browser.waitUntil(
    async () => {
      found = await browser.execute(singleByRole, role, name, true, within);
      return found !== null;
    },
    {
      timeout,
      interval,
      timeoutMsg: `no single displayed ${role} named "${name}"${within ? ` in ${within}` : ""}`,
    },
  );
  // `execute` hands back a plain WebDriver element reference; `$` turns it into an element.
  return await $(found as Parameters<typeof $>[0]);
}

/**
 * The focused element matches `:focus-visible` and looks different from the same element without
 * focus (an unfocused, hidden copy next to it): its outline or its ring is the focus indicator,
 * not a shadow it always has.
 */
export function focusIndicatorShown(): Promise<boolean> {
  return browser.execute(() => {
    const el = document.activeElement as HTMLElement | null;
    if (!el || el === document.body || !el.matches(":focus-visible")) return false;
    const look = (s: CSSStyleDeclaration) =>
      `${s.outlineStyle} ${s.outlineWidth} ${s.outlineColor} | ${s.boxShadow}`;
    const focused = look(getComputedStyle(el));
    const copy = el.cloneNode(false) as HTMLElement;
    copy.removeAttribute("id");
    copy.setAttribute("aria-hidden", "true");
    copy.tabIndex = -1;
    copy.style.position = "absolute";
    copy.style.visibility = "hidden";
    copy.style.pointerEvents = "none";
    el.after(copy);
    const unfocused = look(getComputedStyle(copy));
    copy.remove();
    const style = getComputedStyle(el);
    const visibleOutline = style.outlineStyle !== "none" && parseFloat(style.outlineWidth) > 0;
    return focused !== unfocused && (visibleOutline || style.boxShadow !== "none");
  });
}

/** Browser log entries that report a Content Security Policy violation since the last read. */
export async function cspViolations(): Promise<string[]> {
  const logs = (await browser.getLogs("browser")) as { message: string }[];
  return logs.map((l) => l.message).filter((m) => /Content Security Policy/i.test(m));
}

/** Ends a process tree that this run started itself, by its PID. */
export function killTree(pid: number) {
  spawnSync("taskkill", ["/PID", String(pid), "/T", "/F"], { stdio: "ignore", windowsHide: true });
}

/** Ends one process this run started (not its children), by its PID. */
export function killOne(pid: number) {
  spawnSync("taskkill", ["/PID", String(pid), "/F"], { stdio: "ignore", windowsHide: true });
}

export interface ProcessRow {
  pid: number;
  parent: number;
  path: string;
}

/** One `pid<TAB>parent<TAB>path` line per process; anything else is skipped. */
export function parseProcessTable(stdout: string): ProcessRow[] {
  return stdout
    .split(/\r?\n/)
    .map((line) => line.split("\t"))
    .filter((cols) => cols.length === 3 && /^\d+$/.test(cols[0]) && /^\d+$/.test(cols[1]))
    .map(([pid, parent, path]) => ({ pid: Number(pid), parent: Number(parent), path }));
}

/**
 * The processes below `root` (children, their children, ...). Windows keeps a dead parent's PID
 * in its children, so a process whose parent died is no longer found here.
 */
export function descendantsOf(rows: ProcessRow[], root: number): ProcessRow[] {
  const found: ProcessRow[] = [];
  const seen = new Set([root]);
  for (let grew = true; grew;) {
    grew = false;
    for (const row of rows) {
      if (!seen.has(row.pid) && seen.has(row.parent)) {
        seen.add(row.pid);
        found.push(row);
        grew = true;
      }
    }
  }
  return found;
}

/** The long, final form of a path (the temp folder may be given in 8.3 short form). */
const finalPath = (p: string) => {
  try {
    return realpathSync.native(p).toLowerCase();
  } catch {
    return resolve(p).toLowerCase();
  }
};
const sameFile = (a: string, b: string) => finalPath(a) === finalPath(b);

async function processTable(): Promise<ProcessRow[]> {
  return parseProcessTable(
    await runPowerShell(
      "Get-CimInstance Win32_Process | ForEach-Object" +
        ' { "$($_.ProcessId)`t$($_.ParentProcessId)`t$($_.ExecutablePath)" }',
    ),
  );
}

/** The processes of `exe` that this worker's tauri-driver started (directly or not). */
export async function ourProcesses(exe: string): Promise<number[]> {
  const driver = Number(process.env.HENGST_E2E_DRIVER_PID);
  if (!driver) throw new Error("no tauri-driver PID in this worker");
  return descendantsOf(await processTable(), driver)
    .filter((row) => row.path && sameFile(row.path, exe))
    .map((row) => row.pid);
}

/** The app process behind the current session: exactly one, or an error. */
export async function appPid(): Promise<number> {
  const pids = await ourProcesses(APP_EXE);
  if (pids.length !== 1) throw new Error(`expected one app process, found ${pids.length}`);
  return pids[0];
}

/** The process exists (signal 0 only checks). */
export function alive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

/** Counts the visible, unowned top-level windows of class "Tauri Window" of one process. */
const VISIBLE_APP_WINDOWS = `
using System; using System.Runtime.InteropServices; using System.Text;
public static class HengstE2eWindows {
  delegate bool Visit(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Visit v, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  public static int Count(uint want) {
    int n = 0;
    EnumWindows((h, l) => {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if (pid == want && IsWindowVisible(h) && GetWindow(h, 4) == IntPtr.Zero) {
        var name = new StringBuilder(256); GetClassName(h, name, 256);
        if (name.ToString() == "Tauri Window") n++;
      }
      return true;
    }, IntPtr.Zero);
    return n;
  }
}`;

/**
 * The app's own window is visible: a visible, unowned top-level window of class "Tauri Window"
 * of this process. Not `MainWindowHandle`: a debug build is a console program, and its console
 * window counts as the process's main window, visible while the app window is hidden in the tray.
 */
export async function hasVisibleWindow(pid: number): Promise<boolean> {
  if (!Number.isInteger(pid) || pid <= 0) throw new Error(`bad pid ${pid}`);
  const out = await runPowerShell(
    `Add-Type -TypeDefinition '${VISIBLE_APP_WINDOWS}'; [HengstE2eWindows]::Count(${pid})`,
  );
  const count = Number(out.trim());
  if (out.trim() === "" || !Number.isInteger(count))
    throw new Error(`window count unreadable: ${out}`);
  return count > 0;
}

/**
 * Replaces `navigator.clipboard.writeText` in the page by a recorder, so the app's own copy
 * command can be read back (`copiedTexts`) without touching the machine's clipboard. Only an own
 * property of this page's clipboard object is set (the frozen `Object.prototype` is untouched).
 * `false` when the page has no clipboard API (the app's copy would fail anyway).
 */
export function interceptClipboard(): Promise<boolean> {
  return browser.execute(() => {
    if (!navigator.clipboard) return false;
    const w = window as unknown as { e2eCopied: string[] };
    w.e2eCopied = [];
    Object.defineProperty(navigator.clipboard, "writeText", {
      configurable: true,
      value: (text: string) => {
        w.e2eCopied.push(text);
        return Promise.resolve();
      },
    });
    return true;
  });
}

/** What the app copied since `interceptClipboard`. */
export function copiedTexts(): Promise<string[]> {
  return browser.execute(() => (window as unknown as { e2eCopied?: string[] }).e2eCopied ?? []);
}

/** The whole document as text: rendered text, attribute values and the title. */
export function documentText(): Promise<string> {
  return browser.execute(() => {
    const parts = [document.title, document.documentElement.innerText];
    for (const el of document.querySelectorAll("*")) {
      for (const a of el.attributes) parts.push(a.value);
    }
    // Text in elements that do not render (hidden, display: none) is not in innerText.
    parts.push(document.documentElement.textContent ?? "");
    return parts.join("\n");
  });
}

/**
 * Starts the app again on the same data folder: a new WebDriver session (tauri-driver starts a new
 * app with the same environment). The data-folder guard runs again (`onReload` in wdio.conf.ts).
 */
export async function restartApp() {
  await browser.reloadSession();
}
