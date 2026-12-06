import { clearMocks } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { InstancesHeaderAction, InstancesView } from "@/features/instances/InstancesView";
import { initI18n } from "@/i18n";
import { useApp } from "@/stores/app";
import {
  contentBackend,
  deferred,
  err,
  fabric,
  importPreview,
  source,
} from "@/test/contentBackend";
import { useImports } from "./importStore";

vi.mock("sonner", () => ({ toast: vi.fn(), Toaster: () => null }));

const app = useApp.getState();
const imports = useImports.getState();
beforeEach(() => {
  initI18n("en", "en-US");
  useApp.setState(app, true);
  useImports.setState(imports, true);
  vi.mocked(toast).mockClear();
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(async () => {
  cleanup();
  clearMocks();
  await new Promise((r) => setTimeout(r, 30));
});

type Backend = ReturnType<typeof contentBackend>;

async function show(setup?: (b: Backend) => void) {
  const b = contentBackend([fabric("mods", { name: "Mods", selected: true })]);
  setup?.(b);
  render(
    <TooltipProvider delay={0}>
      <div data-testid="header">
        <InstancesHeaderAction />
      </div>
      <InstancesView />
    </TooltipProvider>,
  );
  await waitFor(() => expect(useApp.getState().instances.status).toBe("ready"));
  return b;
}

const dialog = () => screen.getByRole("dialog");
const button = (name: string | RegExp) => within(dialog()).getByRole("button", { name });
const describedBy = (el: HTMLElement) =>
  document.getElementById(el.getAttribute("aria-describedby") ?? "")?.textContent;

/** "Import", then "From another launcher…". */
async function openDialog(b: Backend) {
  fireEvent.click(within(screen.getByTestId("header")).getAllByRole("button")[0]);
  const menu = await screen.findByRole("menu");
  fireEvent.click(within(menu).getByRole("menuitem", { name: "From another launcher…" }));
  // The dialog is its own chunk: the first load in a run can take a while.
  const d = await screen.findByRole(
    "dialog",
    { name: "Import from another launcher" },
    { timeout: 5000 },
  );
  expect(b.count("import_choose")).toBe(0);
  return d;
}

async function chooseFolder(b: Backend, calls = 1) {
  fireEvent.click(button(/^Choose (another )?folder…$/));
  await waitFor(() => expect(b.count("import_choose")).toBe(calls));
}

/** Opens the dialog, chooses the folder and asks for the preview. */
async function toPreview(b: Backend) {
  await openDialog(b);
  await chooseFolder(b);
  await waitFor(() => expect(button("Show preview").getAttribute("aria-disabled")).toBeNull());
  fireEvent.click(button("Show preview"));
  await within(dialog()).findByRole("button", { name: "Import" });
}

const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
/** A press on a select option as a pointer makes it (Base UI picks on pointer up). */
function pick(option: HTMLElement) {
  fireEvent.pointerDown(option);
  fireEvent.mouseDown(option);
  fireEvent.pointerUp(option);
  fireEvent.mouseUp(option);
  fireEvent.click(option);
}

async function chooseVersion(id: string) {
  const trigger = () => within(dialog()).getByRole("combobox", { name: /Game version/ });
  await waitFor(() => expect(trigger().getAttribute("aria-disabled")).toBeNull());
  fireEvent.click(trigger());
  fireEvent.click(await screen.findByRole("option", { name: new RegExp(`^${escape(id)}`) }));
  await waitFor(() =>
    expect(within(dialog()).getByRole("combobox", { name: /Game version/ }).textContent).toBe(id),
  );
}

describe("Import from another launcher", () => {
  it("opens from the Import menu and asks for a folder first", async () => {
    const b = await show();
    const d = await openDialog(b);
    expect(within(d).getByText(/Prism Launcher, MultiMC, the CurseForge app/)).toBeTruthy();
    const preview = button("Show preview");
    expect(preview.getAttribute("aria-disabled")).toBe("true");
    expect(describedBy(preview)).toBe("Choose a folder first.");
    fireEvent.click(preview);
    await act(async () => {});
    expect(b.count("import_preview")).toBe(0);
  });

  it("names the chosen folder and what it was recognized as, as plain text", async () => {
    const b = await show((b) => {
      b.folder = { kind: "source", source: source({ folderName: "<b>x</b> World" }) };
    });
    await openDialog(b);
    await chooseFolder(b);
    expect(await within(dialog()).findByText("<b>x</b> World")).toBeTruthy();
    expect(dialog().querySelector("b")).toBeNull();
    expect(within(dialog()).getByText("Prism Launcher or MultiMC instance")).toBeTruthy();
    expect(button("Choose another folder…")).toBeTruthy();
  });

  it("a double click opens one folder dialog, and the button says it waits", async () => {
    const gate = deferred();
    const b = await show((b) => {
      b.folderGate = gate.promise;
    });
    await openDialog(b);
    fireEvent.click(button("Choose folder…"));
    fireEvent.click(button(/^Cho/));
    await waitFor(() => expect(b.count("import_choose")).toBe(1));
    expect(button("Choosing folder…").getAttribute("aria-disabled")).toBe("true");
    gate.resolve();
    await within(dialog()).findByRole("button", { name: "Choose another folder…" });
    expect(b.count("import_choose")).toBe(1);
  });

  it("a closed folder dialog changes nothing; a refused one says why in the dialog", async () => {
    const b = await show((b) => {
      b.folder = { kind: "cancelled" };
    });
    await openDialog(b);
    await chooseFolder(b);
    await act(async () => {});
    expect(button("Choose folder…")).toBeTruthy();
    b.folderFails = err("busy");
    await chooseFolder(b, 2);
    expect(await within(dialog()).findByText("Another action is in progress")).toBeTruthy();
  });

  it("the preview of a Prism instance shows what is taken over and what is not", async () => {
    const b = await show((b) => {
      b.importPreview = () =>
        importPreview({
          dropped: ["jvmArgs"],
          skipped: [
            { path: "launcher_accounts.json", reason: "excluded" },
            { path: "logs", reason: "excluded" },
            { path: "saves/link", reason: "link" },
          ],
        });
    });
    await toPreview(b);
    expect(b.of("import_preview")).toEqual([
      { sourceId: "src1", profile: null, game: null, loader: null },
    ]);
    const d = dialog();
    expect(within(d).getByRole("heading", { name: "Prism World" })).toBeTruthy();
    expect(within(d).getByText("1.21.11")).toBeTruthy();
    expect(within(d).getByText("Fabric 0.17.3")).toBeTruthy();
    expect(within(d).getByText("4,096 MB")).toBeTruthy();
    expect(within(d).getByText("2 files, 3 MB")).toBeTruthy();
    expect(within(d).getByText("C:\\Games\\Prism\\instances\\Prism World\\minecraft")).toBeTruthy();
    expect(within(d).getByRole("heading", { name: "Not taken over" })).toBeTruthy();
    expect(within(d).getByText("JVM arguments")).toBeTruthy();
    expect(within(d).getByText("Account, launcher, log and cache files (2)")).toBeTruthy();
    expect(within(d).getByText("launcher_accounts.json")).toBeTruthy();
    expect(within(d).getByText("Links (1)")).toBeTruthy();
    expect(
      within(d).getByText(/Mods and scripts from a foreign folder are foreign code/),
    ).toBeTruthy();
    expect(within(d).getByText(/The folder is copied, not moved/)).toBeTruthy();
  });

  it("a folder without dropped settings shows no such list, a default memory says so", async () => {
    const b = await show((b) => {
      b.importPreview = () => importPreview({ memoryMb: null, loader: null });
    });
    await toPreview(b);
    expect(within(dialog()).queryByRole("heading", { name: "Not taken over" })).toBeNull();
    expect(within(dialog()).getByText("Default")).toBeTruthy();
    expect(within(dialog()).getByText("No loader")).toBeTruthy();
  });

  it("at most 50 skipped names show, the rest is counted", async () => {
    const b = await show((b) => {
      b.importPreview = () =>
        importPreview({
          skipped: Array.from({ length: 60 }, (_, i) => ({
            path: `cache/f${i}`,
            reason: "special" as const,
          })),
        });
    });
    await toPreview(b);
    expect(within(dialog()).getByText("cache/f49")).toBeTruthy();
    expect(within(dialog()).queryByText("cache/f50")).toBeNull();
    expect(within(dialog()).getByText("and 10 more")).toBeTruthy();
  });

  it("the official launcher asks for one of its profiles", async () => {
    const b = await show((b) => {
      b.folder = {
        kind: "source",
        source: source({
          format: "official",
          folderName: ".minecraft",
          profiles: [
            { id: "p1", name: "Survival", version: "1.21.11" },
            { id: "p2", name: "Modded", version: "fabric-loader-0.17.3-1.21.11" },
          ],
        }),
      };
    });
    await openDialog(b);
    await chooseFolder(b);
    const preview = button("Show preview");
    await waitFor(() => expect(describedBy(preview)).toBe("Choose a profile."));
    fireEvent.click(within(dialog()).getByRole("combobox", { name: /Profile/ }));
    pick(await screen.findByRole("option", { name: /^Modded/ }));
    await waitFor(() => expect(button("Show preview").getAttribute("aria-disabled")).toBeNull());
    fireEvent.click(button("Show preview"));
    await waitFor(() => expect(b.count("import_preview")).toBe(1));
    expect(b.of("import_preview")[0]).toMatchObject({ profile: "p2", game: null });
  });

  it("an official folder without profiles can be taken as any game folder", async () => {
    const b = await show((b) => {
      b.folder = { kind: "source", source: source({ format: "official", profiles: [] }) };
    });
    await openDialog(b);
    await chooseFolder(b);
    expect(await within(dialog()).findByText(/has no profile/)).toBeTruthy();
    fireEvent.click(button("Import as any game folder"));
    expect(within(dialog()).getByRole("combobox", { name: /Game version/ })).toBeTruthy();
  });

  it("any game folder needs the game version, and takes the recommended loader build", async () => {
    const b = await show((b) => {
      b.folder = { kind: "source", source: source({ format: "folder", folderName: "game" }) };
    });
    await openDialog(b);
    await chooseFolder(b);
    expect(await within(dialog()).findByText("Any game folder")).toBeTruthy();
    await waitFor(() =>
      expect(describedBy(button("Show preview"))).toBe("Choose the game version."),
    );
    await chooseVersion("1.20.1");
    fireEvent.click(within(dialog()).getByRole("radio", { name: "Fabric" }));
    await waitFor(() =>
      expect(
        within(dialog()).getByRole("combobox", { name: /Loader version/ }).textContent,
      ).toContain("0.17.3"),
    );
    fireEvent.click(button("Show preview"));
    await waitFor(() => expect(b.count("import_preview")).toBe(1));
    expect(b.of("import_preview")[0]).toEqual({
      sourceId: "src1",
      profile: null,
      game: "1.20.1",
      loader: { kind: "fabric", version: "0.17.3" },
    });
  });

  it("a refused CurseForge folder explains why and offers to name the version itself", async () => {
    const b = await show((b) => {
      b.folder = { kind: "source", source: source({ format: "curseForge" }) };
      b.importPreview = (a) => {
        if (a.game === null) throw err("importInvalid", { reason: "version" });
        return importPreview({ format: "folder" });
      };
    });
    await openDialog(b);
    await chooseFolder(b);
    await waitFor(() => expect(button("Show preview").getAttribute("aria-disabled")).toBeNull());
    fireEvent.click(button("Show preview"));
    expect(
      await within(dialog()).findByText(/The game version cannot be read with certainty/),
    ).toBeTruthy();
    fireEvent.click(button("Import as any game folder"));
    await chooseVersion("1.21.11");
    fireEvent.click(button("Show preview"));
    await within(dialog()).findByRole("button", { name: "Import" });
    expect(b.of("import_preview")[1]).toMatchObject({ game: "1.21.11", loader: null });
  });

  it("imports once, can be cancelled while it runs and selects the new instance", async () => {
    const b = await show();
    await toPreview(b);
    fireEvent.click(button("Import"));
    fireEvent.click(button(/^Import/));
    await waitFor(() => expect(b.count("import_start")).toBe(1));
    expect(b.of("import_start")[0]).toMatchObject({ previewId: "ip1" });
    act(() => b.launcherImport().onmessage?.({ event: "started", data: { op: 7 } }));
    expect(within(dialog()).getByText("Copying files…")).toBeTruthy();
    // Escape does not close it while it runs.
    fireEvent.keyDown(dialog(), { key: "Escape" });
    await act(async () => {});
    expect(screen.getByRole("dialog")).toBeTruthy();
    fireEvent.click(button("Cancel"));
    await waitFor(() => expect(b.of("import_cancel")).toEqual([{ op: 7 }]));
    const made = fabric("prism-world", { name: "Prism World" });
    b.instances = [...b.instances, made];
    act(() => b.launcherImport().onmessage?.({ event: "imported", data: { instance: made } }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    // The name sits in its own bidi isolate (FSI ... PDI).
    expect(vi.mocked(toast)).toHaveBeenCalledWith(
      `${String.fromCodePoint(0x2068)}Prism World${String.fromCodePoint(0x2069)} imported`,
    );
    await waitFor(() => expect(b.of("instance_select")).toEqual([{ id: "prism-world" }]));
    await waitFor(() => expect(b.of("import_discard")).toEqual([{ sourceId: "src1" }]));
  });

  it("a failed import shows its error; checking again reads the folder anew", async () => {
    const b = await show();
    await toPreview(b);
    fireEvent.click(button("Import"));
    await waitFor(() => expect(b.count("import_start")).toBe(1));
    act(() => {
      b.launcherImport().onmessage?.({ event: "started", data: { op: 1 } });
      b.launcherImport().onmessage?.({
        event: "failed",
        data: { error: err("importInvalid", { reason: "changed" }) },
      });
    });
    expect(
      await within(dialog()).findByText(/The folder changed since it was checked/),
    ).toBeTruthy();
    expect(within(dialog()).queryByRole("button", { name: "Import" })).toBeNull();
    fireEvent.click(button("Check again"));
    await waitFor(() => expect(b.count("import_preview")).toBe(2));
    await within(dialog()).findByRole("button", { name: "Import" });
  });

  it("closing forgets the folder; Change source goes back to the folder step", async () => {
    const b = await show();
    await toPreview(b);
    fireEvent.click(button("Change source"));
    expect(
      await within(dialog()).findByRole("button", { name: "Choose another folder…" }),
    ).toBeTruthy();
    expect(b.count("import_discard")).toBe(0);
    fireEvent.click(button("Cancel"));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(b.of("import_discard")).toEqual([{ sourceId: "src1" }]));
  });

  it("a pending quit makes the import inert with its reason", async () => {
    const b = await show();
    await toPreview(b);
    act(() => useApp.setState({ quitAsked: 1 }));
    const start = button("Import");
    await waitFor(() => expect(start.getAttribute("aria-disabled")).toBe("true"));
    expect(describedBy(start)).toBe("Hengst Client is closing. Nothing can be changed now.");
    fireEvent.click(start);
    await act(async () => {});
    expect(b.count("import_start")).toBe(0);
  });
});
