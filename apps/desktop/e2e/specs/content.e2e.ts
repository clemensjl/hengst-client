import { existsSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { alertDialog, byRole, cspViolations, dialog, dialogName, MODS_ID } from "../support/app.ts";
import { openView } from "../support/game.ts";

// One app for the whole file, in this order. The data folder holds the instance "E2E Mods" (9.9,
// Fabric 0.99.0). The mock's Modrinth finds "Mock Sodium" (needs "Mock API") and "Mock API" for
// every query; its update check finds nothing newer. This build has no CurseForge key.

const mods = () => join(process.env.HENGST_E2E_HOME!, "instances", MODS_ID, "mods");
const files = () => {
  try {
    return readdirSync(mods()).sort();
  } catch {
    return [];
  }
};

async function segment(name: string) {
  await (await byRole("radio", name, undefined, "main")).click();
}

describe("content", () => {
  before(async () => {
    await openView("Content");
  });

  afterEach(async () => {
    for (let i = 0; i < 3 && (await dialog().isExisting()); i++) await browser.keys("Escape");
  });

  it("starts on the installed list of the selected instance, empty", async () => {
    await byRole("heading", "No mods yet");
    // The name is wrapped in bidi isolates (U+2066..U+2069).
    const shown = await $('[data-slot="content-instance"]').getText();
    expect(shown.replace(/[⁦-⁩]/g, "")).toBe("E2E Mods");
    expect(files()).toEqual([]);
  });

  it("CurseForge without a key shows the hint", async () => {
    await segment("Discover");
    await segment("CurseForge");
    await byRole("heading", "CurseForge is not available in this build");
    await segment("Modrinth");
  });

  it("searches and installs a mod with its dependency", async () => {
    const search = await byRole("searchbox", "Search mods");
    await search.setValue("sodium");
    await browser.keys("Enter");
    await byRole("list", "Search results");
    await (await byRole("button", "Install Mock Sodium", 15_000)).click();
    await expect(dialog()).toBeDisplayed();
    expect(await dialogName()).toBe("Install Mock Sodium");
    // The plan names the dependency before anything is downloaded. By its file: the core titles a
    // dependency with its version name (the mock's is "MOCKapi1 1.0"), not the project title.
    await expect(dialog().$("bdi=mock-api-1.0.jar")).toBeDisplayed();
    await expect(dialog()).toHaveText(expect.stringContaining("Dependency"));
    expect(files()).toEqual([]);
    await (await byRole("button", "Install", undefined, '[role="dialog"]')).click();
    await expect(dialog()).not.toBeExisting({ wait: 30_000 });
    await browser.waitUntil(() => files().length === 2, { timeout: 30_000 });
    expect(files()).toEqual(["mock-api-1.0.jar", "mock-sodium-1.0.jar"]);
  });

  it("lists, disables and enables the installed mods", async () => {
    await segment("Installed");
    await byRole("list", "Installed mods");
    const sw = await byRole("switch", "Mock Sodium active");
    await expect(sw).toHaveAttribute("aria-checked", "true");
    await sw.click();
    await browser.waitUntil(() => files().includes("mock-sodium-1.0.jar.disabled"), {
      timeout: 15_000,
    });
    await expect(sw).toHaveAttribute("aria-checked", "false");
    await sw.click();
    await browser.waitUntil(() => files().includes("mock-sodium-1.0.jar"), { timeout: 15_000 });
  });

  it("checks for updates: the mock has none", async () => {
    await (await byRole("button", "Check for updates", undefined, "main")).click();
    await expect($("main")).toHaveText(expect.stringContaining("All mods are up to date."), {
      wait: 15_000,
    });
    expect(await $$("button*=Update all").length).toBe(0);
  });

  it("removes a mod to the Recycle Bin after asking", async () => {
    // The row by its file (see the plan test for why not by its title).
    await $('[data-content-file="mock-api-1.0.jar"] button[aria-label^="Actions for "]').click();
    await $('[role="menuitem"][aria-label="Remove"]').click();
    await expect(alertDialog()).toBeDisplayed();
    expect(await dialogName()).toMatch(/^Remove .+\?$/);
    await alertDialog().$("button=Move to Recycle Bin").click();
    await expect(alertDialog()).not.toBeExisting({ wait: 15_000 });
    await browser.waitUntil(() => !files().includes("mock-api-1.0.jar"), { timeout: 15_000 });
    // Mock Sodium needed it: the list says so.
    await expect($("main")).toHaveText(expect.stringContaining("These mods needed"));
    expect(existsSync(join(mods(), "mock-sodium-1.0.jar"))).toBe(true);
    // The file this run leaves in the user's Recycle Bin.
    console.log('moved to the Recycle Bin: "mock-api-1.0.jar"');
  });

  it("shows no CSP violation", async () => {
    expect(await cspViolations()).toEqual([]);
  });
});
