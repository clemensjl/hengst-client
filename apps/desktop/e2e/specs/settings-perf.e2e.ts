import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import {
  byRole,
  cspViolations,
  gameDir,
  ourProcesses,
  setScript,
  touchGameFile,
} from "../support/app.ts";
import { mainButton, openView, waitReady, waitRunning } from "../support/game.ts";

// The "Performance" section (DESIGN.md 11.7). One app for the whole file, in this order. The data
// folder has the development account and fake-java as the chosen Java (`seedGame`). The e2e build
// keeps graphics preferences in `<home>/e2e-gpu-store.json` (`FileStore`), never in the registry,
// so the graphics switch is checked against that file.

const home = () => process.env.HENGST_E2E_HOME!;
const java = () => join(home(), "jdk", "bin", "java.exe");

const settingsFile = () =>
  JSON.parse(readFileSync(join(home(), "settings.json"), "utf8")) as {
    memoryAuto?: boolean;
    gc?: string;
    priority?: string;
    gpuHighPerformance?: boolean;
  };

/** The values the e2e build's graphics store holds, by program path. */
const gpuStore = (): Record<string, string> => {
  const file = join(home(), "e2e-gpu-store.json");
  return existsSync(file) ? (JSON.parse(readFileSync(file, "utf8")) as Record<string, string>) : {};
};

/** The entries for the chosen Java (the store keeps its canonical path; compared by its end). */
const javaEntries = () =>
  Object.entries(gpuStore()).filter(([k]) => k.toLowerCase().endsWith("\\jdk\\bin\\java.exe"));

/** The text of the description (the line under) of an element. */
function described(el: WebdriverIO.Element): Promise<string> {
  return browser.execute(
    (node: HTMLElement) => {
      const id = node.getAttribute("aria-describedby") ?? "";
      return (document.getElementById(id)?.textContent ?? "").trim();
    },
    el as unknown as HTMLElement,
  );
}

async function openAdvanced() {
  const advanced = await byRole("button", "Advanced");
  if ((await advanced.getAttribute("aria-expanded")) !== "true") await advanced.click();
  await expect(advanced).toHaveAttribute("aria-expanded", "true");
}

/** Windows' priority class of a process, as PowerShell names it ("AboveNormal"). */
function priorityClass(pid: number): string {
  return execFileSync(
    "powershell.exe",
    ["-NoProfile", "-Command", `(Get-Process -Id ${pid}).PriorityClass`],
    { encoding: "utf8", windowsHide: true },
  ).trim();
}

describe("performance settings", () => {
  after(() => {
    // Whatever failed: a waiting game ends (fake-java also ends itself after 120 s).
    if (existsSync(gameDir())) touchGameFile("release");
  });

  it("chooses memory automatically on a fresh data folder, with the field off", async () => {
    await openView("Settings");
    const auto = await byRole("switch", "Choose memory automatically");
    await expect(auto).toHaveAttribute("aria-checked", "true");
    const field = await byRole("textbox", "Memory");
    await expect(field).toBeDisabled();
    // The value a start picks: one number or a range, never empty once the app info is there.
    await browser.waitUntil(async () => /^\d+( to \d+)?$/.test(await field.getValue()), {
      timeoutMsg: "the field does not show the automatic memory",
    });
    expect(await described(field)).toBe(
      "Set at each start from the number of mods, at most half of the installed memory.",
    );
  });

  it("saves the garbage collector and the priority", async () => {
    await openView("Settings");
    await openAdvanced();
    await expect(await byRole("radio", "Automatic (G1)")).toHaveAttribute("aria-checked", "true");
    const g1 = await byRole("radio", "G1");
    await g1.click();
    await browser.waitUntil(() => settingsFile().gc === "g1", { timeoutMsg: "G1 was not saved" });
    await expect(g1).toHaveAttribute("aria-checked", "true");
    // One tab stop for the group, arrows move and save: G1 to ZGC. A choice made while the
    // previous one is still saving is ignored on purpose, and the file is written before the
    // app hears back: give the save of G1 its round trip first.
    await browser.pause(500);
    await browser.keys("ArrowRight");
    await browser.waitUntil(() => settingsFile().gc === "zgc", {
      timeoutMsg: "the arrow key did not choose ZGC",
    });

    const priority = await byRole("switch", "Higher priority for the game");
    await expect(priority).toHaveAttribute("aria-checked", "false");
    expect(await described(priority)).toBe(
      "Windows gives the game more processor time than other programs.",
    );
    await priority.click();
    await browser.waitUntil(() => settingsFile().priority === "aboveNormal", {
      timeoutMsg: "the priority was not saved",
    });
  });

  it("the graphics switch is off and writes nothing until a start", async () => {
    await openView("Settings");
    await openAdvanced();
    const gpu = await byRole("switch", "High-performance graphics for Java");
    await expect(gpu).toHaveAttribute("aria-checked", "false");
    await expect($("main")).toHaveText(expect.stringContaining("Not set."));
    await gpu.click();
    await browser.waitUntil(() => settingsFile().gpuHighPerformance === true, {
      timeoutMsg: "the graphics switch was not saved",
    });
    await expect($("main")).toHaveText(expect.stringContaining("Set at the next game start."));
    expect(javaEntries()).toEqual([]);
  });

  it("a start writes the preference for the started Java and runs it above normal", async () => {
    setScript(["out perf", "wait release"]);
    await openView("Play");
    await (await mainButton("Play")).click();
    await waitRunning();
    expect(javaEntries().map(([, v]) => v)).toEqual(["GpuPreference=2;"]);
    const games = await ourProcesses(java());
    expect(games).toHaveLength(1);
    expect(priorityClass(games[0])).toBe("AboveNormal");
    touchGameFile("release");
    await waitReady();
  });

  it("switching the graphics preference off takes it back", async () => {
    await openView("Settings");
    await openAdvanced();
    await expect($("main")).toHaveText(expect.stringContaining("Set for 1 Java file."));
    const gpu = await byRole("switch", "High-performance graphics for Java");
    await gpu.click();
    await browser.waitUntil(() => settingsFile().gpuHighPerformance === false, {
      timeoutMsg: "the graphics switch was not saved",
    });
    await expect($("main")).toHaveText(expect.stringContaining("Not set."));
    expect(javaEntries()).toEqual([]);
  });

  it("logged no Content Security Policy violation", async () => {
    expect(await cspViolations()).toEqual([]);
  });
});
