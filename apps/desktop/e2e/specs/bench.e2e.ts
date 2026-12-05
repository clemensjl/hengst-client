import { existsSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { BENCH_ID, byRole, cspViolations, dialog, dialogName } from "../support/app.ts";
import { GUARD_WAIT_MS, openView } from "../support/game.ts";

// One app for the whole file, in this order. "E2E Measured" is 1.21.11 with Fabric 0.99.0, the
// mock serves that pair, its API mod and the Hengst mod's jar, and the data folder holds the
// companion manifest of `e2e/fixtures/e2e-companion.json`: the pair is offered. Java is fake-java
// (copied as java.exe), the account the development one.
//
// Pitfalls (as in the other specs): the click guard of a button that changed its label (wait
// GUARD_WAIT_MS); names in dialog titles carry bidi isolates (`plain`); a measurement makes its
// benchmark instances itself, so fake-java's script and the recorded result go into each new
// instance folder the moment it appears, before its preparation ends. fake-java cannot read the
// run's `firstRun`: the recorded result says false, so in this spec the world-creating run counts
// too (the unit tests cover the real split).

const home = () => process.env.HENGST_E2E_HOME!;
const instances = () => {
  try {
    return readdirSync(join(home(), "instances")).sort();
  } catch {
    return [];
  }
};
const plain = (s: string) => s.replace(/[⁦-⁩]/g, "");
const primary = () => dialog().$('button[data-variant="primary"]');

const RECORDED = JSON.stringify({
  schema: 1,
  valid: true,
  problems: [],
  firstRun: false,
  world: "hengst-bench",
  seed: 1,
  warmupSeconds: 30,
  measureSeconds: 60,
  degreesPerSecond: 6.0,
  pitch: 0.0,
  frames: 6000,
  durationMs: 60000.0,
  avgFps: 100.0,
  onePercentLowFps: 50.0,
  medianFrameMs: 10.0,
  p99FrameMs: 20.0,
  maxFrameMs: 40.0,
  focusShare: 1.0,
  gameVersion: "1.21.11",
  javaVersion: "21.0.5",
  gc: ["G1 Young Generation"],
  maxMemoryMb: 512,
  modCount: 3,
  renderer: "E2E GPU",
});

/** Waits for the next benchmark instance and gives it fake-java's script. */
async function scriptNewInstance(before: string[], script: string[]) {
  let made = "";
  await browser.waitUntil(
    () => {
      made = instances().find((id) => !before.includes(id)) ?? "";
      return made !== "" && existsSync(join(home(), "instances", made, "instance.json"));
    },
    { timeout: 30_000, interval: 50, timeoutMsg: "no benchmark instance appeared" },
  );
  const dir = join(home(), "instances", made);
  writeFileSync(join(dir, "recorded.json"), RECORDED);
  writeFileSync(join(dir, "fake-java.txt"), script.join("\n") + "\n");
  return made;
}

async function openMeasure() {
  await openView("Content");
  await (await byRole("button", "Measure…", undefined, "main")).click();
  await expect(dialog()).toBeDisplayed();
  expect(plain(await dialogName())).toBe("Measure E2E Measured");
}

describe("measuring", () => {
  let bench = "";

  it("says how long it takes and that the game window has to stay in front", async () => {
    await openMeasure();
    await expect(dialog()).toHaveText(expect.stringContaining("Takes about 30 minutes"));
    await expect(dialog()).toHaveText(
      expect.stringContaining("The game window has to stay in front the whole time"),
    );
    // Vanilla only, one round: two runs.
    for (const name of ["Balanced", "Max FPS"]) {
      const box = await dialog().$(`label*=${name}`);
      if (await box.isExisting()) await box.click();
    }
    await dialog().$('[role="radio"]=1').click();
    await expect(dialog()).toHaveText(expect.stringContaining("Takes about 5 minutes"));
  });

  it("measures with progress per run and shows medians with the conditions", async () => {
    const before = instances();
    await primary().click();
    bench = await scriptNewInstance(before, ["bench recorded.json", "exit 0"]);
    expect(bench).not.toBe(BENCH_ID);
    const status = dialog().$('[role="status"]');
    await expect(status).toHaveText(expect.stringContaining("Run 1 of 2"), { wait: 120_000 });
    await expect(dialog().$("table")).toBeDisplayed({ wait: 120_000 });
    const text = await dialog().$("table").getText();
    expect(text).toContain("Vanilla");
    expect(text).toContain("2 counted");
    expect(text).toContain("100.0");
    await expect(dialog()).toHaveText(expect.stringContaining("Graphics: E2E GPU"));
    // The measured instance is untouched: no mods folder appeared in it.
    expect(existsSync(join(home(), "instances", BENCH_ID, "mods"))).toBe(false);
    await primary().click();
    await expect(dialog()).not.toBeExisting({ wait: 10_000 });
  });

  it("cancels: the run's game ends and no figures are shown", async () => {
    writeFileSync(join(home(), "instances", bench, "fake-java.txt"), "wait never-there\n");
    await openMeasure();
    for (const name of ["Balanced", "Max FPS"]) {
      const box = await dialog().$(`label*=${name}`);
      if (await box.isExisting()) await box.click();
    }
    await dialog().$('[role="radio"]=1').click();
    await primary().click();
    const status = dialog().$('[role="status"]');
    await expect(status).toHaveText(expect.stringContaining("Run 1 of 2"), { wait: 120_000 });
    // "Cancel measuring" is inert until the backend named the measurement.
    await browser.pause(GUARD_WAIT_MS);
    await dialog().$("button=Cancel measuring").click();
    await expect(dialog()).toHaveText(expect.stringContaining("The measurement was canceled."), {
      wait: 30_000,
    });
    expect(await dialog().$("table").isExisting()).toBe(false);
    await dialog().$("button=Cancel").click();
    await expect(dialog()).not.toBeExisting({ wait: 10_000 });
  });

  it("shows no CSP violation", async () => {
    expect(await cspViolations()).toEqual([]);
  });
});
