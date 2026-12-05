import { readdirSync } from "node:fs";
import { join } from "node:path";
import { alertDialog, byRole, cspViolations, dialog, dialogName } from "../support/app.ts";
import { GUARD_WAIT_MS, openView } from "../support/game.ts";

// One app for the whole file, in this order. The mock also lists 1.21.11 (with Fabric 0.99.0) and
// serves the Hengst mod's jar and the API mod it needs; the data folder holds the manifest of
// `e2e/fixtures/e2e-companion.json`, which an `e2e` build reads instead of the built-in one.

const API_FILE = "mock-fabric-api-1.0.jar";
const JAR = "hengst-mod-0.1.0+1.21.11.jar";
const home = () => process.env.HENGST_E2E_HOME!;
const instanceIds = () => {
  try {
    return readdirSync(join(home(), "instances")).sort();
  } catch {
    return [];
  }
};
let made = "";
const files = () => {
  try {
    return readdirSync(join(home(), "instances", made, "mods")).sort();
  } catch {
    return [];
  }
};
const plain = (s: string) => s.replace(/[⁦-⁩]/g, "");
const versionTrigger = () => dialog().$$('[role="combobox"]')[0];
const primary = () => dialog().$('button[data-variant="primary"]');

describe("Hengst mod", () => {
  it("is on for 1.21.11 with Fabric and installs with the instance", async () => {
    await openView("Instances");
    await $("button=Create instance").click();
    await expect(dialog()).toBeDisplayed();
    // Wait for the version list to settle before choosing from it.
    await expect(versionTrigger()).toHaveText("9.9");
    await versionTrigger().click();
    const option = $('[role="option"]*=1.21.11');
    await option.waitForDisplayed();
    await option.click();
    await expect(versionTrigger()).toHaveText("1.21.11");
    await dialog().$('[role="radio"]=Fabric').click();
    await expect(dialog().$('[aria-haspopup="listbox"]*=0.99.0')).toBeDisplayed();
    const sw = await byRole("switch", "Install the Hengst mod", undefined, '[role="dialog"]');
    await expect(sw).toHaveAttribute("aria-checked", "true");
    // Vanilla: the step after creating is the mod's alone.
    await dialog().$('[role="radio"]=Vanilla').click();
    const before = instanceIds();
    await dialog().$("button=Create instance").click();

    await browser.waitUntil(
      async () => plain(await dialogName()) === "Hengst mod for 1.21.11 Fabric",
      { timeoutMsg: "the Hengst mod step did not open" },
    );
    made = instanceIds().filter((id) => !before.includes(id))[0];
    expect(made).toBeTruthy();
    await expect(dialog()).toHaveText(expect.stringContaining("Hengst"));
    expect(files()).toEqual([]);
    // The button turned from "Create instance" into "Install Hengst mod": wait out its click guard.
    await browser.pause(GUARD_WAIT_MS);
    await expect(primary()).toHaveText("Install Hengst mod");
    await primary().click();
    await expect(dialog()).not.toBeExisting({ wait: 60_000 });
    expect(files()).toEqual([JAR, API_FILE].sort());
  });

  it("Content lists it from Hengst Client and switches it off", async () => {
    await openView("Content");
    await byRole("list", "Installed mods");
    const row = $(`[data-content-file="${JAR}"]`);
    await expect(row).toBeDisplayed();
    await expect(row).toHaveText(expect.stringContaining("Hengst Client"));
    // Installed: no "Add Hengst mod…" line.
    expect(await $$("button=Add Hengst mod…").length).toBe(0);
    const sw = await byRole("switch", "Hengst active", undefined, "main");
    await sw.click();
    await browser.waitUntil(() => files().includes(`${JAR}.disabled`), { timeout: 15_000 });
    await expect(sw).toHaveAttribute("aria-checked", "false");
  });

  it("removes it, then adds it again on a click", async () => {
    await $(`[data-content-file="${JAR}"] button[aria-label^="Actions for "]`).click();
    await $('[role="menuitem"][aria-label="Remove"]').click();
    await expect(alertDialog()).toBeDisplayed();
    await alertDialog().$("button=Move to Recycle Bin").click();
    await expect(alertDialog()).not.toBeExisting({ wait: 15_000 });
    await browser.waitUntil(() => !files().some((f) => f.startsWith("hengst-mod-")), {
      timeout: 15_000,
    });
    console.log(`moved to the Recycle Bin: "${JAR}.disabled"`);

    await expect($("main")).toHaveText(expect.stringContaining("Hengst mod: not installed"), {
      wait: 15_000,
    });
    expect(files()).toEqual([API_FILE]);
    await (await byRole("button", "Add Hengst mod…", undefined, "main")).click();
    await expect(dialog()).toBeDisplayed();
    expect(plain(await dialogName())).toBe("Add the Hengst mod to 1.21.11 Fabric");
    await expect(dialog().$("bdi=Hengst")).toBeDisplayed();
    await browser.pause(GUARD_WAIT_MS);
    await primary().click();
    await expect(dialog()).not.toBeExisting({ wait: 60_000 });
    await browser.waitUntil(() => files().includes(JAR), { timeout: 15_000 });
    await expect($("main")).not.toHaveText(expect.stringContaining("Hengst mod: not installed"));
  });

  it("shows no CSP violation", async () => {
    expect(await cspViolations()).toEqual([]);
  });
});
