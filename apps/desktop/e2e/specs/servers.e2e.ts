import { createServer, type Server } from "node:net";
import { alertDialog, byRole, dialog, dialogName, GAME_NAME } from "../support/app.ts";
import { openView } from "../support/game.ts";

// One app for the whole file. The data folder holds the instance "E2E Game" and no favorite. A
// server status mock runs in this process on 127.0.0.1 (hengst-testkit has none): it answers the
// status request with a MOTD that carries markup and a formatting code, which the dialog must show
// as plain text.

const MOTD = "<b>E2E</b> \u{a7}aMock";
const STATUS = JSON.stringify({
  version: { name: "1.21.11", protocol: 774 },
  players: { max: 20, online: 3, sample: [{ name: "Mira_K", id: "0" }] },
  description: MOTD,
});

function varint(n: number): number[] {
  const out: number[] = [];
  do {
    let b = n & 0x7f;
    n >>>= 7;
    if (n !== 0) b |= 0x80;
    out.push(b);
  } while (n !== 0);
  return out;
}

/** The status response: length, packet 0, the JSON as a length-prefixed string. */
function statusPacket(json: string): Buffer {
  const text = Buffer.from(json, "utf8");
  const body = Buffer.from([0, ...varint(text.length), ...text]);
  return Buffer.from([...varint(body.length), ...body]);
}

let mock: Server;
let address = "";
let contacted = 0;

// The instance has no server list, so the only listed rows (not the skeleton's) are favorites.
const favorites = () => dialog().$$("ul[aria-labelledby] > li");
const footer = '[data-slot="dialog-footer"]';

async function openServers() {
  await openView("Instances");
  await $(`aria/Actions for ${GAME_NAME}`).click();
  await $('[role="menuitem"]=Servers…').click();
  await expect(dialog()).toBeDisplayed();
  expect(await dialogName()).toBe(`Servers for ${GAME_NAME}`);
}

describe("servers", () => {
  before(async () => {
    mock = createServer((sock) => {
      contacted += 1;
      // The first bytes are the handshake and the status request; the answer follows.
      sock.once("data", () => sock.write(statusPacket(STATUS)));
      sock.on("error", () => {});
    });
    await new Promise<void>((done) => mock.listen(0, "127.0.0.1", done));
    const port = (mock.address() as { port: number }).port;
    address = `127.0.0.1:${port}`;
  });

  after(async () => {
    await new Promise<void>((done) => mock.close(() => done()));
  });

  it("adds a favorite without contacting it", async () => {
    await openServers();
    await expect(dialog()).toHaveText(expect.stringContaining("No servers yet"));
    await dialog().$("aria/Name").setValue("E2E Mock");
    await dialog().$("aria/Address").setValue(address);
    await (await byRole("button", "Add to favorites", undefined, '[role="dialog"]')).click();
    await browser.waitUntil(async () => (await favorites()).length === 1, {
      timeoutMsg: "the favorite is not listed",
    });
    await expect(dialog()).toHaveText(expect.stringContaining(address));
    await browser.pause(500);
    expect(contacted).toBe(0);
  });

  it("pings it on Refresh and shows its MOTD as text", async () => {
    await (await byRole("button", "Refresh", undefined, footer)).click();
    await browser.waitUntil(async () => (await dialog().getText()).includes("<b>E2E</b> Mock"), {
      timeout: 15_000,
      timeoutMsg: "no answer of the mock",
    });
    expect(contacted).toBe(1);
    const [row] = await favorites();
    // Markup stays text, the formatting code is gone, no element came from the server.
    await expect(row.$("b")).not.toBeExisting();
    await expect(row).toHaveText(expect.stringContaining("3/20"));
    await expect(row).toHaveText(expect.stringContaining("Mira_K"));
  });

  it("removes it only after the confirmation, and pings nothing on reopening", async () => {
    const [row] = await favorites();
    await row.$("button=Remove").click();
    await expect(alertDialog()).toBeDisplayed();
    expect(await dialogName()).toBe(`Remove E2E Mock from favorites?`);
    await alertDialog().$("button=Remove").click();
    await expect(alertDialog()).not.toBeExisting();
    await browser.waitUntil(async () => (await favorites()).length === 0, {
      timeoutMsg: "the favorite is still listed",
    });
    await (await byRole("button", "Close", undefined, footer)).click();
    await expect(dialog()).not.toBeExisting();
    await openServers();
    await browser.pause(500);
    expect(contacted).toBe(1);
  });
});
