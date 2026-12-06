import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import {
  byRole,
  CRASH_REPORT,
  dialog,
  dialogName,
  GAME_NAME,
  pickPath,
  setScript,
} from "../support/app.ts";
import { mainButton, openView, START, waitReady } from "../support/game.ts";

// One app for the whole file. The data folder holds the playable instance "E2E Game" (fake-java,
// the development account) with a crash report of a missing Fabric dependency and a game log.

const saved = () => join(process.env.HENGST_E2E_HOME!, "saved-crash-report.txt");

async function openFromRow() {
  await openView("Instances");
  await $(`aria/Actions for ${GAME_NAME}`).click();
  await $('[role="menuitem"]=Crash cause…').click();
  await expect(dialog()).toBeDisplayed();
  expect(await dialogName()).toBe(`Crash cause of ${GAME_NAME}`);
}

async function closeDialog() {
  await (await byRole("button", "Close", undefined, '[role="dialog"]')).click();
  await expect(dialog()).not.toBeExisting();
}

describe("crash cause", () => {
  it("names the cause, its mod, the line and the file from the row menu", async () => {
    await openFromRow();
    await expect(dialog()).toHaveText(expect.stringContaining("Required mods are missing"), {
      wait: 30_000,
    });
    await expect(dialog()).toHaveText(expect.stringContaining("fabric-api"));
    await expect(dialog()).toHaveText(expect.stringContaining("Install fabric-api, any version."));
    await expect(dialog()).toHaveText(expect.stringContaining(CRASH_REPORT));
    // No folder of the data folder is shown.
    await expect(dialog()).not.toHaveText(expect.stringContaining(process.env.HENGST_E2E_HOME!));
  });

  it("saves the report where the save dialog points, without a path in the page", async () => {
    pickPath(saved());
    await (await byRole("button", "Save report…", undefined, '[role="dialog"]')).click();
    await browser.waitUntil(() => existsSync(saved()), {
      timeout: 30_000,
      timeoutMsg: "no report was written",
    });
    const text = readFileSync(saved(), "utf8");
    expect(text).toMatch(/^Hengst Client \S+ crash report/);
    expect(text).toContain("Missing mods");
    expect(text).toContain(CRASH_REPORT);
    expect(text).not.toContain(process.env.HENGST_E2E_HOME!);
    await expect(dialog()).not.toHaveText(expect.stringContaining(saved()));
    await closeDialog();
  });

  it("an unexpected exit offers Show cause for the instance of that run", async () => {
    await openView("Play");
    setScript(["out about to fail", "exit 1"]);
    await (await mainButton("Play")).click();
    await expect($("main")).toHaveText(expect.stringContaining("The game closed unexpectedly"), {
      wait: START.timeout,
    });
    await (await mainButton("Show cause")).click();
    await expect(dialog()).toBeDisplayed();
    expect(await dialogName()).toBe(`Crash cause of ${GAME_NAME}`);
    await expect(dialog()).toHaveText(expect.stringContaining("Required mods are missing"), {
      wait: 30_000,
    });
    await closeDialog();
    await (await mainButton("Dismiss")).click();
    await waitReady();
  });
});
