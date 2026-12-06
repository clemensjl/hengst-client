import { readdirSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import {
  byRole,
  dialog,
  dialogName,
  GAME_ID,
  pickPath,
  PRISM_NAME,
  prismDir,
} from "../support/app.ts";
import { openView } from "../support/game.ts";

// One app for the whole file. The data folder holds the instance "E2E Game"; next to it lies a
// Prism Launcher instance "E2E Prism" (9.9 without a loader, JVM arguments, an account file and a
// log), which the (stand-in) folder dialog picks.

const home = () => process.env.HENGST_E2E_HOME!;
const instancesDir = () => join(home(), "instances");
const imported = () => readdirSync(instancesDir()).filter((id) => id !== GAME_ID);

describe("import from another launcher", () => {
  before(async () => {
    await openView("Instances");
  });

  after(() => {
    rmSync(prismDir(home()), { recursive: true, force: true });
  });

  it("recognizes the Prism folder chosen in the (stand-in) folder dialog", async () => {
    await (await byRole("button", "Import", undefined, "header")).click();
    await (await byRole("menuitem", "From another launcher…")).click();
    await expect(dialog()).toBeDisplayed({ wait: 15_000 });
    expect(await dialogName()).toBe("Import from another launcher");
    pickPath(prismDir(home()));
    await (await byRole("button", "Choose folder…", undefined, '[role="dialog"]')).click();
    await expect(dialog()).toHaveText(
      expect.stringContaining("Prism Launcher or MultiMC instance"),
      { wait: 15_000 },
    );
  });

  it("the preview names the instance and what is not taken over", async () => {
    await (await byRole("button", "Show preview", undefined, '[role="dialog"]')).click();
    await (await byRole("button", "Import", 15_000, '[role="dialog"]')).waitForDisplayed();
    await expect(dialog()).toHaveText(expect.stringContaining(PRISM_NAME));
    await expect(dialog()).toHaveText(expect.stringContaining("9.9"));
    await expect(dialog()).toHaveText(expect.stringContaining("3,072 MB"));
    await expect(dialog()).toHaveText(expect.stringContaining("JVM arguments"));
    await expect(dialog()).toHaveText(expect.stringContaining("launcher_accounts.json"));
    await expect(dialog()).toHaveText(expect.stringContaining("foreign code"));
    expect(imported()).toEqual([]);
  });

  it("imports it: the new instance is selected and focused, the source stays", async () => {
    await (await byRole("button", "Import", undefined, '[role="dialog"]')).click();
    await expect(dialog()).not.toBeExisting({ wait: 30_000 });
    await browser.waitUntil(() => imported().length === 1, { timeout: 30_000 });
    const [id] = imported();
    expect(readFileSync(join(instancesDir(), id, "config", "e2e.txt"), "utf8")).toBe("from prism");
    expect(readdirSync(join(instancesDir(), id))).not.toContain("launcher_accounts.json");
    expect(readFileSync(join(prismDir(home()), "minecraft", "config", "e2e.txt"), "utf8")).toBe(
      "from prism",
    );
    const row = $(`[data-instance-row="${id}"]`);
    await expect(row).toHaveAttribute("aria-current", "true");
    await expect(row).toBeFocused();
  });
});
