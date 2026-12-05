import { readdirSync } from "node:fs";
import { join } from "node:path";
import { byRole, cspViolations, dialog, dialogName, MODS_ID, MODS_NAME } from "../support/app.ts";
import { GUARD_WAIT_MS, openView } from "../support/game.ts";

// One app for the whole file, in this order. The data folder holds "E2E Mods" (9.9, Fabric) and
// the profile catalogue of `e2e/fixtures/e2e-profiles.json`: Balanced is Mock Sodium, Max FPS is
// Mock Sodium plus "Mock Missing", which has no project and is left out. Mock Sodium needs Mock
// API, so a profile installs two files.

const home = () => process.env.HENGST_E2E_HOME!;
const modsOf = (id: string) => {
  try {
    return readdirSync(join(home(), "instances", id, "mods")).sort();
  } catch {
    return [];
  }
};
const instanceIds = () => readdirSync(join(home(), "instances")).sort();
const plain = (s: string) => s.replace(/[⁦-⁩]/g, "");
const MOD_FILES = ["mock-api-1.0.jar", "mock-sodium-1.0.jar"];

/** The primary button of the open dialog. */
const primary = () => dialog().$('button[data-variant="primary"]');

describe("performance profiles", () => {
  it("creates an instance with Max FPS: the plan and the left-out slot show before installing", async () => {
    await openView("Instances");
    await $("button=Create instance").click();
    await expect(dialog()).toBeDisplayed();
    // Wait for the version list to settle on the mock's latest release.
    await expect(dialog().$$('[role="combobox"]')[0]).toHaveText("9.9");
    await dialog().$('[role="radio"]=Fabric').click();
    await expect(dialog().$('[aria-haspopup="listbox"]*=0.99.0')).toBeDisplayed();
    const maxFps = dialog().$('[role="radio"]=Max FPS');
    await expect(maxFps).toHaveAttribute("aria-checked", "true");
    const before = instanceIds();
    await dialog().$("button=Create instance").click();

    await browser.waitUntil(
      async () => plain(await dialogName()) === "Performance profile for 9.9 Fabric",
      {
        timeoutMsg: "the profile step did not open",
      },
    );
    // The instance exists already, nothing is installed yet.
    const made = instanceIds().filter((id) => !before.includes(id));
    expect(made).toHaveLength(1);
    await expect(dialog()).toHaveText(expect.stringContaining("Mock Sodium"));
    await expect(dialog()).toHaveText(expect.stringContaining("Mock API"));
    expect(plain(await dialog().getText())).toContain("Not available for 9.9: Mock Missing");
    expect(modsOf(made[0])).toEqual([]);

    // The button turned from "Create instance" into "Install profile": wait out its click guard.
    await browser.pause(GUARD_WAIT_MS);
    await expect(primary()).toHaveText("Install profile");
    await primary().click();
    await expect(dialog()).not.toBeExisting({ wait: 60_000 });
    expect(modsOf(made[0])).toEqual(MOD_FILES);
    const row = $("aria/Actions for 9.9 Fabric");
    await expect(row).toBeDisplayed();
  });

  it("Content names the applied profile and the slot it left out", async () => {
    await openView("Content");
    await expect($("main")).toHaveText(expect.stringContaining("Profile: Max FPS"));
    const notes = $('[data-slot="profile-notes"]');
    await expect(notes).toBeDisplayed();
    expect(plain(await notes.getText())).toBe("Not available for 9.9: Mock Missing");
  });

  it("applies Balanced to an existing instance", async () => {
    await openView("Content");
    // Switch the view to "E2E Mods" (the new instance is selected after creating).
    await $('[data-slot="content-instance"]').click();
    await $(`[role="option"]*=${MODS_NAME}`).click();
    await expect($("main")).toHaveText(expect.stringContaining("Profile: none"));
    await (await byRole("button", "Apply profile…", undefined, "main")).click();
    await expect(dialog()).toBeDisplayed();
    expect(plain(await dialogName())).toBe(`Apply a profile to ${MODS_NAME}`);
    await dialog().$('[role="radio"]=Balanced').click();
    await expect(dialog().$('[role="radio"]=Balanced')).toHaveAttribute("aria-checked", "true");
    // Wait for the plan of Balanced (the plan list settles before the click).
    await expect(dialog()).toHaveText(expect.stringContaining("Mock Sodium"));
    expect(plain(await dialog().getText())).not.toContain("Mock Missing");
    await expect(primary()).not.toHaveAttribute("aria-disabled", "true");
    await primary().click();
    await expect(dialog()).not.toBeExisting({ wait: 60_000 });
    expect(modsOf(MODS_ID)).toEqual(MOD_FILES);
    await expect($("main")).toHaveText(expect.stringContaining("Profile: Balanced"));
  });

  it("logged no Content Security Policy violation", async () => {
    expect(await cspViolations()).toEqual([]);
  });
});
