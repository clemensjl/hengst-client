import { clearMocks } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { InstancesView } from "@/features/instances/InstancesView";
import { initI18n } from "@/i18n";
import { useApp } from "@/stores/app";
import { backup, backupsBackend, deferred, err, instance } from "@/test/backupsBackend";
import { watchAnnouncements } from "@/test/liveRegion";

vi.mock("sonner", () => ({ toast: vi.fn(), Toaster: () => null }));

const app = useApp.getState();
beforeEach(() => {
  initI18n("en", "en-US");
  useApp.setState(app, true);
  vi.mocked(toast).mockClear();
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(async () => {
  cleanup();
  clearMocks();
  await new Promise((r) => setTimeout(r, 30));
});

/** 6 Dec 2026, two backups a day apart and an older one of an earlier instance. */
const NEW = 1_796_000_000;
const OLD = NEW - 86_400;
const when = (secs: number) =>
  new Intl.DateTimeFormat("en", { dateStyle: "medium", timeStyle: "short" }).format(
    new Date(secs * 1000),
  );

async function show(
  backups = [backup(NEW), backup(OLD, { otherInstance: true, files: 1 })],
  setup?: (b: ReturnType<typeof backupsBackend>) => void,
) {
  const b = backupsBackend(
    [
      instance("alpha", { name: "Alpha", selected: true }),
      instance("bad", { name: "Bad", status: "broken", game: "" }),
    ],
    backups,
  );
  setup?.(b);
  render(
    <TooltipProvider delay={0}>
      <InstancesView />
    </TooltipProvider>,
  );
  await waitFor(() => expect(useApp.getState().instances.status).toBe("ready"));
  return b;
}

const openMenu = async (name: string) => {
  fireEvent.click(screen.getByRole("button", { name: `Actions for ${name}` }));
  return screen.findByRole("menu");
};

async function openBackups() {
  const menu = await openMenu("Alpha");
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Backups…" }));
  return screen.findByRole("dialog");
}

const dialog = () => screen.getByRole("dialog");
const confirm = () => screen.getByRole("alertdialog");
const button = (name: string, within_: HTMLElement = dialog()) =>
  within(within_).getByRole("button", { name });
const rows = () =>
  within(within(dialog()).getByRole("list", { name: "Backups" })).getAllByRole("listitem");

describe("Backups entry", () => {
  it("sits in the row menu between Open folder and Delete, for readable instances only", async () => {
    await show();
    const menu = await openMenu("Alpha");
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((i) => i.textContent),
    ).toEqual(["Open folder", "Backups…", "Crash cause…", "Servers…", "Delete"]);
    fireEvent.keyDown(menu, { key: "Escape" });
    const broken = await openMenu("Bad");
    expect(within(broken).queryByRole("menuitem", { name: "Backups…" })).toBeNull();
  });
});

describe("Backups dialog", () => {
  it("lists the backups newest first with date, size, files and the earlier-instance badge", async () => {
    const b = await show();
    const d = await openBackups();
    expect(within(d).getByRole("heading", { name: "Backups of ⁨Alpha⁩" })).toBeTruthy();
    await waitFor(() => expect(rows()).toHaveLength(2));
    expect(b.of("backups_list")).toEqual([{ instance: "alpha" }]);
    const [first, second] = rows();
    expect(within(first).getByText(when(NEW))).toBeTruthy();
    expect(within(first).getByText("3 MB")).toBeTruthy();
    expect(within(first).getByText("2 files")).toBeTruthy();
    expect(within(first).queryByText("Earlier instance")).toBeNull();
    expect(within(second).getByText("1 file")).toBeTruthy();
    expect(within(second).getByText("Earlier instance")).toBeTruthy();
    expect(
      within(first)
        .getByRole("button", { name: `Restore the backup from ${when(NEW)}` })
        .getAttribute("data-variant"),
    ).toBe("secondary");
    expect(
      within(first)
        .getByRole("button", { name: `Delete the backup from ${when(NEW)}` })
        .getAttribute("data-variant"),
    ).toBe("ghost");
    // One primary: "Back up now" in the footer, "Close" next to it.
    expect(button("Back up now").getAttribute("data-variant")).toBe("primary");
    expect(within(d).getAllByRole("button", { name: "Close" }).length).toBe(2);
  });

  it("says what a backup holds when there is none", async () => {
    await show([]);
    const d = await openBackups();
    expect(await within(d).findByRole("heading", { name: "No backups yet" })).toBeTruthy();
    expect(within(d).getByText(/the whole instance folder/)).toBeTruthy();
    expect(button("Back up now").getAttribute("data-variant")).toBe("primary");
  });

  it("shows skeleton rows only after 200 ms, then a failed list with Try again", async () => {
    const gate = deferred();
    const b = await show(undefined, (b) => {
      b.listGate = gate.promise;
      b.listFails = err("fileSystem");
    });
    const d = await openBackups();
    expect(d.querySelector('[data-slot="skeleton-row"]')).toBeNull();
    await waitFor(() => expect(d.querySelector('[data-slot="skeleton-row"]')).not.toBeNull());
    gate.resolve();
    expect(await within(d).findByText("Try again")).toBeTruthy();
    b.listGate = null;
    b.listFails = null;
    fireEvent.click(button("Try again"));
    await waitFor(() => expect(rows()).toHaveLength(2));
  });

  it("backs up once, shows the phase and blocks closing until it ends", async () => {
    const b = await show([]);
    await openBackups();
    await within(dialog()).findByRole("heading", { name: "No backups yet" });
    const watch = watchAnnouncements();
    const go = button("Back up now");
    fireEvent.click(go);
    fireEvent.click(go);
    await waitFor(() => expect(b.count("backup_create")).toBe(1));
    expect(b.of("backup_create")[0].instance).toBe("alpha");
    expect(button("Backing up…").getAttribute("aria-disabled")).toBe("true");
    // Cancel waits for the backend to name the operation.
    expect(button("Cancel").getAttribute("aria-disabled")).toBe("true");
    act(() => b.emit({ event: "started", data: { op: 4 } }));
    expect(button("Cancel").getAttribute("aria-disabled")).toBeNull();
    await waitFor(() => expect(watch.announced()).toContain("Backing up"));
    // Neither Escape nor the close button ends the dialog while it runs.
    const x = within(dialog()).getAllByRole("button", { name: "Close" }).at(-1)!;
    expect(x.getAttribute("aria-disabled")).toBe("true");
    fireEvent.keyDown(dialog(), { key: "Escape" });
    fireEvent.click(x);
    await act(async () => {});
    expect(screen.getByRole("dialog")).toBeTruthy();
    b.backups = [backup(NEW)];
    act(() => b.emit({ event: "created", data: { backup: backup(NEW), skipped: 3 } }));
    await waitFor(() => expect(rows()).toHaveLength(1));
    expect(toast).toHaveBeenCalledWith("Backup created");
    expect(
      within(dialog()).getByText("3 entries were skipped (shortcuts or special files)."),
    ).toBeTruthy();
    expect(button("Back up now").getAttribute("aria-disabled")).toBeNull();
    watch.stop();
  });

  it("cancel stops a running backup and says nothing was saved", async () => {
    const b = await show([]);
    await openBackups();
    await within(dialog()).findByRole("heading", { name: "No backups yet" });
    fireEvent.click(button("Back up now"));
    await waitFor(() => expect(b.count("backup_create")).toBe(1));
    act(() => b.emit({ event: "started", data: { op: 7 } }));
    fireEvent.click(button("Cancel"));
    await waitFor(() => expect(b.of("backup_cancel")).toEqual([{ op: 7 }]));
    act(() => b.emit({ event: "cancelled" }));
    expect(await within(dialog()).findByText(/The backup was canceled/)).toBeTruthy();
    expect(button("Back up now")).toBeTruthy();
  });

  it("a failed backup shows its error in the dialog", async () => {
    const b = await show([]);
    await openBackups();
    await within(dialog()).findByRole("heading", { name: "No backups yet" });
    fireEvent.click(button("Back up now"));
    await waitFor(() => expect(b.count("backup_create")).toBe(1));
    act(() =>
      b.emit({
        event: "failed",
        data: { error: err("notEnoughSpace", { neededMb: "2048", freeMb: "10" }) },
      }),
    );
    expect(await within(dialog()).findByText("Not enough free space")).toBeTruthy();
    // The normalizer of Testing Library turns the non-breaking space into a plain one.
    expect(within(dialog()).getByText(/2,048 MB/)).toBeTruthy();
  });

  it("restores only after the confirmation and tells what was not taken over", async () => {
    const b = await show(undefined, (b) => {
      b.restore = () => ({ previousKept: false, reset: ["javaPath"] });
    });
    await openBackups();
    await waitFor(() => expect(rows()).toHaveLength(2));
    fireEvent.click(
      within(rows()[0]).getByRole("button", { name: `Restore the backup from ${when(NEW)}` }),
    );
    const c = await screen.findByRole("alertdialog");
    expect(within(c).getByText(`Restore the backup from ${when(NEW)}?`)).toBeTruthy();
    expect(
      within(c).getByText(
        "The current state of ⁨Alpha⁩ (worlds, settings, mods) is replaced completely and moved to the Recycle Bin.",
      ),
    ).toBeTruthy();
    await waitFor(() => expect(document.activeElement).toBe(button("Keep", c)));
    expect(b.count("backup_restore")).toBe(0);
    const go = button("Restore", c);
    expect(go.getAttribute("data-variant")).toBe("destructive");
    fireEvent.click(go);
    fireEvent.click(go);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(b.of("backup_restore")).toEqual([
      { instance: "alpha", name: `backup-${NEW}.zip`, otherInstance: false },
    ]);
    expect(toast).toHaveBeenCalledWith(`Backup from ${when(NEW)} restored`);
    expect(
      within(dialog()).getByText(/The Java path of the backup was not taken over/),
    ).toBeTruthy();
  });

  it("keeping the instance restores nothing", async () => {
    const b = await show();
    await openBackups();
    await waitFor(() => expect(rows()).toHaveLength(2));
    fireEvent.click(within(rows()[0]).getAllByRole("button")[0]);
    fireEvent.click(button("Keep", await screen.findByRole("alertdialog")));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(b.count("backup_restore")).toBe(0);
  });

  it("a backup of an earlier instance needs a second, own confirmation", async () => {
    const b = await show();
    await openBackups();
    await waitFor(() => expect(rows()).toHaveLength(2));
    fireEvent.click(within(rows()[1]).getAllByRole("button")[0]);
    fireEvent.click(button("Restore", await screen.findByRole("alertdialog")));
    // Not sent yet: the second question comes first.
    const second = await screen.findByText("Restore a backup of an earlier instance?");
    expect(b.count("backup_restore")).toBe(0);
    expect(within(confirm()).getByText(/deleted and created again/)).toBeTruthy();
    expect(second).toBeTruthy();
    fireEvent.click(button("Restore the earlier instance", confirm()));
    await waitFor(() => expect(b.count("backup_restore")).toBe(1));
    expect(b.of("backup_restore")[0]).toEqual({
      instance: "alpha",
      name: `backup-${OLD}.zip`,
      otherInstance: true,
    });
  });

  it("a refusal for an earlier instance asks the second question instead of trying again", async () => {
    const b = await show(undefined, (b) => {
      b.restore = (_name, other) => {
        if (!other) throw err("backupOtherInstance");
        return { previousKept: false, reset: [] };
      };
    });
    await openBackups();
    await waitFor(() => expect(rows()).toHaveLength(2));
    fireEvent.click(within(rows()[0]).getAllByRole("button")[0]);
    fireEvent.click(button("Restore", await screen.findByRole("alertdialog")));
    expect(await screen.findByText("Restore a backup of an earlier instance?")).toBeTruthy();
    expect(b.count("backup_restore")).toBe(1);
    fireEvent.click(button("Keep", confirm()));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(b.count("backup_restore")).toBe(1);
  });

  it("a restore the backend refuses shows why in the confirmation", async () => {
    await show(undefined, (b) => {
      b.restore = () => {
        throw err("instanceRunning", { id: "alpha" });
      };
    });
    await openBackups();
    await waitFor(() => expect(rows()).toHaveLength(2));
    fireEvent.click(within(rows()[0]).getAllByRole("button")[0]);
    fireEvent.click(button("Restore", await screen.findByRole("alertdialog")));
    expect(await within(confirm()).findByText("Currently running")).toBeTruthy();
  });

  it("a previous state the Recycle Bin did not take is a warning with Open data folder", async () => {
    const b = await show(undefined, (b) => {
      b.restore = () => ({ previousKept: true, reset: [] });
    });
    await openBackups();
    await waitFor(() => expect(rows()).toHaveLength(2));
    fireEvent.click(within(rows()[0]).getAllByRole("button")[0]);
    fireEvent.click(button("Restore", await screen.findByRole("alertdialog")));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(within(dialog()).getByText(/could not be moved to the Recycle Bin/)).toBeTruthy();
    fireEvent.click(button("Open data folder"));
    await waitFor(() => expect(b.of("open_location")).toEqual([{ target: { kind: "dataDir" } }]));
  });

  it("deletes a backup after its confirmation", async () => {
    const b = await show();
    await openBackups();
    await waitFor(() => expect(rows()).toHaveLength(2));
    fireEvent.click(
      within(rows()[0]).getByRole("button", { name: `Delete the backup from ${when(NEW)}` }),
    );
    const c = await screen.findByRole("alertdialog");
    expect(within(c).getByText(`Delete the backup from ${when(NEW)}?`)).toBeTruthy();
    expect(
      within(c).getByText(
        "The backup file is deleted for good. The instance itself stays as it is.",
      ),
    ).toBeTruthy();
    await waitFor(() => expect(document.activeElement).toBe(button("Keep", c)));
    fireEvent.click(button("Delete", c));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(b.of("backup_delete")).toEqual([{ instance: "alpha", name: `backup-${NEW}.zip` }]);
    expect(toast).toHaveBeenCalledWith("Backup deleted");
    await waitFor(() => expect(rows()).toHaveLength(1));
  });

  it("while the game runs, Restore and Back up now are inert with the reason on top", async () => {
    useApp.setState({ activeInstance: "alpha" });
    const b = await show();
    await openBackups();
    await waitFor(() => expect(rows()).toHaveLength(2));
    const reason = "⁨Alpha⁩ is running. Stop the game to back it up or restore a backup.";
    expect(within(dialog()).getByText(reason)).toBeTruthy();
    const restore = within(rows()[0]).getAllByRole("button")[0];
    for (const el of [restore, button("Back up now")]) {
      expect(el.getAttribute("aria-disabled")).toBe("true");
      expect(document.getElementById(el.getAttribute("aria-describedby")!)?.textContent).toBe(
        reason,
      );
    }
    fireEvent.click(restore);
    fireEvent.click(button("Back up now"));
    await act(async () => {});
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(b.count("backup_create")).toBe(0);
  });

  it("closing returns focus to the row's action button", async () => {
    await show();
    await openBackups();
    await waitFor(() => expect(rows()).toHaveLength(2));
    fireEvent.click(within(dialog()).getAllByRole("button", { name: "Close" })[0]);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() =>
      expect(document.activeElement).toBe(
        screen.getByRole("button", { name: "Actions for Alpha" }),
      ),
    );
  });

  it("long names wrap in the title and stay plain text", async () => {
    const long = `${"W".repeat(64)}<b>x</b>`;
    const b = backupsBackend([instance("alpha", { name: long, selected: true })], []);
    render(
      <TooltipProvider delay={0}>
        <InstancesView />
      </TooltipProvider>,
    );
    await waitFor(() => expect(useApp.getState().instances.status).toBe("ready"));
    fireEvent.click(screen.getByRole("button", { name: `Actions for ${long}` }));
    const menu = await screen.findByRole("menu");
    fireEvent.click(within(menu).getByRole("menuitem", { name: "Backups…" }));
    const d = await screen.findByRole("dialog");
    expect(d.querySelector("b")).toBeNull();
    expect(b.count("backups_list")).toBe(1);
  });
});
