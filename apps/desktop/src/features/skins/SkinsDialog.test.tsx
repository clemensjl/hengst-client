import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { toast } from "sonner";
import { describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { AccountChip } from "@/features/accounts/AccountChip";
import { AccountDialogs } from "@/features/accounts/AccountDialogs";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { SkinProfileDto } from "@/ipc/bindings/SkinProfileDto";
import { useApp } from "@/stores/app";
import { installAccountsTestLifecycle, isPrimary } from "@/test/accountsHarness";
import { watchAnnouncements } from "@/test/liveRegion";
import { account, cape, picked, profile, skinsBackend } from "@/test/skinsBackend";

vi.mock("sonner", () => ({ toast: vi.fn(), Toaster: () => null }));
installAccountsTestLifecycle();

const mira = account("a", "Mira_K", { selected: true });
/** A name as the UI interpolates it: in a first-strong isolate. */
const iso = (name: string) => `\u{2068}${name}\u{2069}`;
const err = (code: string, extra: Partial<ErrorDto> = {}): ErrorDto =>
  ({ code, params: {}, action: null, detail: "d", ...extra }) as ErrorDto;

async function show(accounts = [mira], initial: SkinProfileDto = profile()) {
  const b = skinsBackend(accounts, initial);
  render(
    <TooltipProvider delay={0}>
      <AccountChip />
      <AccountDialogs />
    </TooltipProvider>,
  );
  await useApp.getState().loadAccounts();
  return b;
}

async function openMenu() {
  fireEvent.click(screen.getByRole("button", { name: /^Account: / }));
  return screen.findByRole("menu");
}

/** Opens the dialog from the menu and waits for the profile. */
async function openSkins(b: ReturnType<typeof skinsBackend>) {
  const menu = await openMenu();
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Skin and cape…" }));
  const d = await screen.findByRole("dialog");
  await waitFor(() => expect(b.count("skins_profile")).toBe(1));
  return d;
}

const dialog = () => screen.getByRole("dialog");
const button = (name: string | RegExp) => within(dialog()).getByRole("button", { name });
const upload = () => button("Upload skin");
const settle = () => act(() => new Promise((r) => setTimeout(r, 0)));

describe("Skin and cape entry", () => {
  it("sits first after the separator, for the selected Microsoft account", async () => {
    await show([mira, account("b", "Jonas_T")]);
    const menu = await openMenu();
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((i) => i.textContent),
    ).toEqual(["Skin and cape…", "Add account", "Sign out"]);
  });

  it("is missing for the development account and for an account that needs to sign in again", async () => {
    const b = await show([account("offline-dev", "Dev", { kind: "offlineDev", selected: true })]);
    let menu = await openMenu();
    expect(within(menu).queryByRole("menuitem", { name: "Skin and cape…" })).toBeNull();
    fireEvent.keyDown(menu, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    b.accounts = [account("c", "Old_Mate", { selected: true, signInRequired: true })];
    await act(() => useApp.getState().loadAccounts());
    menu = await openMenu();
    expect(within(menu).queryByRole("menuitem", { name: "Skin and cape…" })).toBeNull();
  });
});

describe("Skin and cape dialog", () => {
  it("names the account, says that it is not verified and shows the skin flat from both sides", async () => {
    const b = await show([mira], profile({ capes: [cape("c1", "Migrator", true)] }));
    const d = await openSkins(b);
    expect(
      within(d).getByRole("heading", { name: `Skin and cape of ${iso("Mira_K")}` }),
    ).toBeTruthy();
    expect(b.of("skins_profile")).toEqual([{ accountId: "a" }]);
    expect(within(d).getByText("Not verified")).toBeTruthy();
    expect(
      within(d).getByText(
        "This feature has not been checked against the real service yet. Changes may fail or look different than shown here.",
      ),
    ).toBeTruthy();
    await screen.findByRole("img", { name: "Skin from the front" });
    expect(within(d).getByRole("img", { name: "Skin from behind" })).toBeTruthy();
    expect(within(d).getByRole("img", { name: "Cape from the front" })).toBeTruthy();
    expect(within(d).getByRole("img", { name: "Cape from behind" })).toBeTruthy();
    // Drawn pixel for pixel, at a fixed size.
    const front = within(d).getByRole("img", { name: "Skin from the front" });
    expect(front.tagName).toBe("CANVAS");
    expect(front.className).toContain("pixelated");
    // One primary button: Upload skin.
    expect([...d.querySelectorAll("button")].filter(isPrimary).map((x) => x.textContent)).toEqual([
      "Upload skin",
    ]);
  });

  it("shows an empty field for the default skin instead of a picture, and no reset", async () => {
    const b = await show([mira], profile({ skin: null }));
    const d = await openSkins(b);
    expect(await within(d).findByText("Default skin")).toBeTruthy();
    expect(within(d).getByText("This account uses one of the game's default skins.")).toBeTruthy();
    expect(within(d).queryByRole("img", { name: "Skin from the front" })).toBeNull();
    expect(within(d).queryByRole("button", { name: "Reset to default" })).toBeNull();
  });

  it("says so when the skin is set but its picture could not be loaded", async () => {
    const b = await show([mira], profile({ skin: { variant: "slim", texture: null } }));
    const d = await openSkins(b);
    expect(await within(d).findByText("No preview")).toBeTruthy();
    expect(within(d).getByRole("button", { name: "Reset to default" })).toBeTruthy();
    // The model of the current skin is preselected.
    expect(within(d).getByRole("radio", { name: "Slim" }).getAttribute("aria-checked")).toBe(
      "true",
    );
  });

  it("shows skeletons after 200 ms while the profile loads, then an error with Try again", async () => {
    let release!: () => void;
    const b = await show();
    b.profileGate = new Promise((r) => (release = r));
    b.profileFails = err("network");
    const menu = await openMenu();
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Skin and cape…" }));
    expect(dialog().querySelector("[aria-busy='true']")).toBeNull();
    act(() => {
      vi.advanceTimersByTime(250);
    });
    expect(dialog().querySelector("[aria-busy='true']")).not.toBeNull();
    vi.useRealTimers();
    await act(async () => release());
    expect(await within(dialog()).findByText("No connection")).toBeTruthy();
    b.profileGate = null;
    b.profileFails = null;
    fireEvent.click(button("Try again"));
    await screen.findByRole("img", { name: "Skin from the front" });
    expect(b.count("skins_profile")).toBe(2);
  });

  it("a sign-in that expired offers to sign in again, for this account", async () => {
    const b = await show();
    b.profileFails = err("loginExpired", {
      params: { name: "Mira_K" },
      action: { kind: "signIn" },
    });
    await openSkins(b);
    fireEvent.click(await within(dialog()).findByRole("button", { name: "Sign in again" }));
    expect(
      await screen.findByRole("heading", { name: `Sign in ${iso("Mira_K")} again` }),
    ).toBeTruthy();
  });

  it("lists the capes after No cape, names as plain isolated text", async () => {
    const long = "A".repeat(32);
    const b = await show(
      [mira],
      profile({ capes: [cape("c1", "Migrator", true), cape("c2", long), cape("c3", null)] }),
    );
    const d = await openSkins(b);
    const group = await within(d).findByRole("radiogroup", { name: "Cape" });
    const radios = within(group).getAllByRole("radio");
    expect(radios.map((r) => r.textContent)).toEqual([
      "No cape",
      iso("Migrator"),
      iso(long),
      "Unnamed cape",
    ]);
    expect(radios[1].getAttribute("aria-checked")).toBe("true");
  });

  it("says when the account has no capes", async () => {
    const b = await show([mira], profile({ capes: [] }));
    const d = await openSkins(b);
    expect(await within(d).findByText("This account has no capes")).toBeTruthy();
    expect(within(d).queryByRole("radiogroup", { name: "Cape" })).toBeNull();
  });

  it("choosing a cape sends it at once; No cape hides it; a refusal shows at the group and keeps the cape", async () => {
    const b = await show(
      [mira],
      profile({ capes: [cape("c1", "Migrator", true), cape("c2", "Vanilla")] }),
    );
    const d = await openSkins(b);
    const group = await within(d).findByRole("radiogroup", { name: "Cape" });
    fireEvent.click(within(group).getByRole("radio", { name: iso("Vanilla") }));
    await waitFor(() => expect(b.of("cape_show")).toEqual([{ accountId: "a", capeId: "c2" }]));
    await waitFor(() => expect(toast).toHaveBeenCalledWith("Cape changed"));
    expect(
      within(group)
        .getByRole("radio", { name: iso("Vanilla") })
        .getAttribute("aria-checked"),
    ).toBe("true");
    fireEvent.click(within(group).getByRole("radio", { name: "No cape" }));
    await waitFor(() => expect(b.of("cape_hide")).toEqual([{ accountId: "a" }]));
    await waitFor(() => expect(toast).toHaveBeenCalledWith("Cape hidden"));
    b.capeFails = err("skinsRateLimited", { action: { kind: "retry" } });
    fireEvent.click(within(group).getByRole("radio", { name: iso("Migrator") }));
    expect(await within(d).findByText("Too many changes in a short time")).toBeTruthy();
    expect(within(group).getByRole("radio", { name: "No cape" }).getAttribute("aria-checked")).toBe(
      "true",
    );
  });

  it("upload stays inert until a file is chosen, then sends the preview with the model once", async () => {
    const b = await show();
    const d = await openSkins(b);
    const live = watchAnnouncements();
    await screen.findByRole("img", { name: "Skin from the front" });
    expect(upload().getAttribute("aria-disabled")).toBe("true");
    expect(document.getElementById(upload().getAttribute("aria-describedby")!)?.textContent).toBe(
      "Choose a skin file first.",
    );
    fireEvent.click(upload());
    await settle();
    expect(b.count("skin_upload")).toBe(0);
    fireEvent.click(button("Choose skin file…"));
    await within(d).findByText(/Preview of the chosen file/);
    expect(live.announced()).toContain("File chosen. The preview shows it.");
    expect(button("Choose another file…")).toBeTruthy();
    fireEvent.click(within(d).getByRole("radio", { name: "Slim" }));
    expect(upload().getAttribute("aria-disabled")).toBeNull();
    const primary = upload();
    fireEvent.click(primary);
    fireEvent.click(primary);
    expect(primary.textContent).toBe("Uploading…");
    await waitFor(() => expect(toast).toHaveBeenCalledWith("Skin uploaded"));
    expect(b.of("skin_upload")).toEqual([{ accountId: "a", previewId: "p1", variant: "slim" }]);
    // The file is uploaded; the next upload needs a new one.
    expect(upload().getAttribute("aria-disabled")).toBe("true");
    expect(within(d).queryByText(/Preview of the chosen file/)).toBeNull();
  });

  it("a closed file dialog changes nothing; a refused file says what a skin is", async () => {
    const b = await show();
    const d = await openSkins(b);
    b.choice = { kind: "cancelled" };
    fireEvent.click(button("Choose skin file…"));
    await waitFor(() => expect(b.count("skin_choose")).toBe(1));
    await settle();
    expect(upload().getAttribute("aria-disabled")).toBe("true");
    b.chooseFails = err("skinInvalid");
    fireEvent.click(button("Choose skin file…"));
    expect(await within(d).findByText("This file does not work as a skin")).toBeTruthy();
    expect(within(d).getByText(/64×64 or 64×32 pixels, at most 24 KB/)).toBeTruthy();
  });

  it("a refused upload shows its error with Try again, which uploads the same file", async () => {
    const b = await show();
    const d = await openSkins(b);
    b.choice = picked("p7");
    fireEvent.click(button("Choose skin file…"));
    await within(d).findByText(/Preview of the chosen file/);
    b.uploadFails = [err("skinsRateLimited", { action: { kind: "retry" } })];
    fireEvent.click(upload());
    expect(await within(d).findByText("Too many changes in a short time")).toBeTruthy();
    fireEvent.click(button("Try again"));
    await waitFor(() => expect(toast).toHaveBeenCalledWith("Skin uploaded"));
    expect(b.of("skin_upload").map((a) => a.previewId)).toEqual(["p7", "p7"]);
  });

  it("reset asks first; Keep sends nothing, Reset shows the default skin", async () => {
    const b = await show();
    await openSkins(b);
    fireEvent.click(await within(dialog()).findByRole("button", { name: "Reset to default" }));
    const confirm = await screen.findByRole("alertdialog");
    expect(
      within(confirm).getByRole("heading", {
        name: `Reset the skin of ${iso("Mira_K")} to the default?`,
      }),
    ).toBeTruthy();
    const keep = within(confirm).getByRole("button", { name: "Keep" });
    await waitFor(() => expect(document.activeElement).toBe(keep));
    fireEvent.click(keep);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(b.count("skin_reset")).toBe(0);
    fireEvent.click(within(dialog()).getByRole("button", { name: "Reset to default" }));
    const again = await screen.findByRole("alertdialog");
    fireEvent.click(within(again).getByRole("button", { name: "Reset" }));
    await waitFor(() => expect(toast).toHaveBeenCalledWith("Skin reset to the default"));
    expect(b.of("skin_reset")).toEqual([{ accountId: "a" }]);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(await within(dialog()).findByText("Default skin")).toBeTruthy();
  });
});
