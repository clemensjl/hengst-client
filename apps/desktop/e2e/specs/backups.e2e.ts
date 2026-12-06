import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import {
  alertDialog,
  byRole,
  dialog,
  dialogName,
  GAME_ID,
  GAME_NAME,
  gameDir,
  setScript,
  touchGameFile,
} from "../support/app.ts";
import { mainButton, openView, waitReady, waitRunning } from "../support/game.ts";

// One app for the whole file. The data folder holds the playable instance "E2E Game" (fake-java,
// the development account) and no backup. Each step builds on the one before.

const backupsDir = () => join(process.env.HENGST_E2E_HOME!, "backups", GAME_ID);
const backups = () => (existsSync(backupsDir()) ? readdirSync(backupsDir()) : []);
const marker = () => join(gameDir(), "e2e-backup.txt");
const rows = () => dialog().$$('ul[aria-label="Backups"] > li');

async function openBackups() {
  await openView("Instances");
  await $(`aria/Actions for ${GAME_NAME}`).click();
  await $('[role="menuitem"]=Backups…').click();
  await expect(dialog()).toBeDisplayed();
  expect(await dialogName()).toBe(`Backups of ${GAME_NAME}`);
}

async function closeBackups() {
  await (await byRole("button", "Close", undefined, '[data-slot="dialog-footer"]')).click();
  await expect(dialog()).not.toBeExisting();
}

describe("backups", () => {
  before(() => {
    writeFileSync(marker(), "before");
  });

  it("backs the instance up and lists the backup", async () => {
    await openBackups();
    await expect(dialog()).toHaveText(expect.stringContaining("No backups yet"));
    await (await byRole("button", "Back up now", undefined, '[role="dialog"]')).click();
    await browser.waitUntil(async () => (await rows()).length === 1, {
      timeout: 30_000,
      timeoutMsg: "no backup in the list",
    });
    expect(backups()).toHaveLength(1);
  });

  it("restores it only after the confirmation", async () => {
    writeFileSync(marker(), "after");
    const [row] = await rows();
    await row.$("button=Restore…").click();
    await expect(alertDialog()).toBeDisplayed();
    expect(await dialogName()).toMatch(/^Restore the backup from .+\?$/);
    // "Keep" changes nothing.
    await alertDialog().$("button=Keep").click();
    await expect(alertDialog()).not.toBeExisting();
    expect(readFileSync(marker(), "utf8")).toBe("after");
    await row.$("button=Restore…").click();
    await alertDialog().$("button=Restore").click();
    await expect(alertDialog()).not.toBeExisting({ wait: 30_000 });
    expect(readFileSync(marker(), "utf8")).toBe("before");
  });

  it("deletes it only after the confirmation", async () => {
    const [row] = await rows();
    await row.$("button=Delete…").click();
    await expect(alertDialog()).toBeDisplayed();
    expect(await dialogName()).toMatch(/^Delete the backup from .+\?$/);
    await alertDialog().$("button=Delete").click();
    await expect(alertDialog()).not.toBeExisting();
    await browser.waitUntil(async () => (await rows()).length === 0, {
      timeoutMsg: "the backup is still listed",
    });
    expect(backups()).toEqual([]);
    await closeBackups();
  });

  it("a running game makes Back up now and Restore inert", async () => {
    // A backup to restore, made while nothing runs.
    await openBackups();
    await (await byRole("button", "Back up now", undefined, '[role="dialog"]')).click();
    await browser.waitUntil(async () => (await rows()).length === 1, { timeout: 30_000 });
    await closeBackups();

    setScript(["out held", "wait release", "out released"]);
    await openView("Play");
    await (await mainButton("Play")).click();
    await waitRunning();
    try {
      await openBackups();
      await expect(dialog()).toHaveText(
        expect.stringContaining("Stop the game to back it up or restore a backup."),
      );
      const [row] = await rows();
      const restore = await row.$("button=Restore…");
      await expect(restore).toHaveAttribute("aria-disabled", "true");
      await restore.click();
      await browser.pause(300);
      await expect(alertDialog()).not.toBeExisting();
      const create = await byRole("button", "Back up now", undefined, '[role="dialog"]');
      await expect(create).toHaveAttribute("aria-disabled", "true");
      await create.click();
      await browser.pause(300);
      expect(backups()).toHaveLength(1);
      await closeBackups();
    } finally {
      touchGameFile("release");
    }
    await openView("Play");
    await waitReady();
  });
});
