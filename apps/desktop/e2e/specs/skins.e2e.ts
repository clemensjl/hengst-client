import { cspViolations, dialog, dialogName } from "../support/app.ts";

// One app for the whole file, in this order. hengst-mock has no skin service: the dialog shows its
// notice and then the error panel of the failed profile request. Nothing reaches a real service.
//
// TODO(window): once hengst-mock answers the profile, skin and cape routes, check here the flat
// views (two canvases named "Skin from the front" and "Skin from behind"), a chosen file through
// `pickPath`, the upload with the Slim model, the reset confirmation and the cape group.

const SIGN_IN = { timeout: 30_000 };
const ENTRY = '[role="menuitem"]*=Skin and cape';

async function openAccountMenu() {
  await $('[aria-haspopup="menu"]').click();
  await $('[role="menu"]').waitForDisplayed();
}

describe("skins", () => {
  afterEach(async () => {
    if (await $('[role="menu"]').isExisting()) await browser.keys("Escape");
  });

  it("has no entry for the development account", async () => {
    await $("aria/Choose account").click();
    await $('[role="menuitemradio"]*=Dev').click();
    await $("aria/Account: Dev").waitForDisplayed();
    await openAccountMenu();
    await expect($(ENTRY)).not.toBeExisting();
    await browser.keys("Escape");
  });

  it("opens for a Microsoft account with the notice and shows the error without the service", async () => {
    await openAccountMenu();
    await $('[role="menuitem"]*=Add account').click();
    await dialog().$("aria/Sign in with Microsoft").click();
    await $("aria/Account: E2EPlayer").waitForDisplayed(SIGN_IN);

    await openAccountMenu();
    await $(ENTRY).click();
    await expect(dialog()).toBeDisplayed();
    expect(await dialogName()).toBe("Skin and cape of E2EPlayer");
    await expect(dialog()).toHaveText(expect.stringContaining("Not verified"));
    await expect(dialog()).toHaveText(
      expect.stringContaining("This feature has not been checked against the real service yet."),
    );
    await expect(dialog().$("button=Try again")).toBeDisplayed({ wait: 30_000 });
    // No picture and no upload without a profile.
    await expect(dialog().$('canvas[role="img"]')).not.toBeExisting();
    await expect(dialog().$("button=Upload skin")).toHaveAttribute("aria-disabled", "true");

    await dialog().$("button=Close").click();
    await expect(dialog()).not.toBeExisting();
    expect(await cspViolations()).toEqual([]);
  });
});
