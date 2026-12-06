import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { byRole, dialog, dialogName, GAME_ID, PACK_NAME, pickPack } from "../support/app.ts";
import { mainButton, openView, waitReady, waitRunning } from "../support/game.ts";

// One app for the whole file. The data folder holds the playable instance "E2E Game" (fake-java,
// the development account) and the pack `e2e-pack.mrpack` (9.9 without a loader, no downloads;
// overrides: a config file, a jar without platform origin and fake-java's script).

const instancesDir = () => join(process.env.HENGST_E2E_HOME!, "instances");
const imported = () => readdirSync(instancesDir()).filter((id) => id !== GAME_ID);

describe("modpack import", () => {
  before(async () => {
    await openView("Instances");
  });

  it("previews the pack chosen in the (stand-in) file dialog", async () => {
    pickPack();
    await (await byRole("button", "Import", undefined, "header")).click();
    await (await byRole("menuitem", "Modpack file (.mrpack)…")).click();
    await expect(dialog()).toBeDisplayed({ wait: 15_000 });
    expect(await dialogName()).toBe("Import modpack");
    await expect(dialog()).toHaveText(expect.stringContaining(PACK_NAME));
    await expect(dialog()).toHaveText(expect.stringContaining("9.9"));
    await expect(dialog()).toHaveText(expect.stringContaining("1 file without platform origin"));
    await expect(dialog()).toHaveText(expect.stringContaining("mods/extra.jar"));
    expect(imported()).toEqual([]);
  });

  it("imports it: the new instance is selected and focused", async () => {
    await (await byRole("button", "Import", undefined, '[role="dialog"]')).click();
    await expect(dialog()).not.toBeExisting({ wait: 30_000 });
    await browser.waitUntil(() => imported().length === 1, { timeout: 30_000 });
    const [id] = imported();
    expect(readFileSync(join(instancesDir(), id, "config", "e2e.txt"), "utf8")).toBe(
      "from the pack",
    );
    const row = $(`[data-instance-row="${id}"]`);
    await expect(row).toHaveAttribute("aria-current", "true");
    await expect(row).toBeFocused();
  });

  it("the imported instance starts", async () => {
    const [id] = imported();
    await openView("Play");
    await expect($("main")).toHaveText(expect.stringContaining(PACK_NAME));
    await (await mainButton("Play")).click();
    await waitRunning();
    // fake-java's script from the pack waits for this file, then the game ends.
    writeFileSync(join(instancesDir(), id, "release-pack"), "");
    await waitReady();
  });
});
