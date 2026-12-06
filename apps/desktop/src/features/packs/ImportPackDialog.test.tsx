import { clearMocks } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { InstancesHeaderAction, InstancesView } from "@/features/instances/InstancesView";
import { initI18n } from "@/i18n";
import { useApp } from "@/stores/app";
import { contentBackend, deferred, err, fabric, instance, preview } from "@/test/contentBackend";
import { usePacks } from "./packStore";

vi.mock("sonner", () => ({ toast: vi.fn(), Toaster: () => null }));

const app = useApp.getState();
const packs = usePacks.getState();
beforeEach(() => {
  initI18n("en", "en-US");
  useApp.setState(app, true);
  usePacks.setState(packs, true);
  vi.mocked(toast).mockClear();
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(async () => {
  cleanup();
  clearMocks();
  await new Promise((r) => setTimeout(r, 30));
});

async function show(setup?: (b: ReturnType<typeof contentBackend>) => void) {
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

/** The header's first button: the "Import" menu (its label changes while the file dialog is open). */
const importButton = () => within(screen.getByTestId("header")).getAllByRole("button")[0];
const dialog = () => screen.getByRole("dialog");

/** "Import", then its item "Modpack file (.mrpack)…". */
async function chooseFile() {
  fireEvent.click(importButton());
  const menu = await screen.findByRole("menu");
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Modpack file (.mrpack)…" }));
}

async function openPreview(b: ReturnType<typeof contentBackend>) {
  await chooseFile();
  await waitFor(() => expect(b.count("pack_choose")).toBe(1));
  return screen.findByRole("dialog");
}

describe("Import modpack", () => {
  it("is a secondary menu next to Create instance, with the pack file first", async () => {
    await show();
    const header = within(screen.getByTestId("header")).getAllByRole("button");
    expect(header.map((x) => x.textContent)).toEqual(["Import", "Create instance"]);
    expect(importButton().getAttribute("data-variant")).toBe("secondary");
    fireEvent.click(importButton());
    const menu = await screen.findByRole("menu");
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((x) => x.textContent),
    ).toEqual(["Modpack file (.mrpack)…", "From another launcher…"]);
  });

  it("a closed file dialog does nothing", async () => {
    const b = await show();
    await chooseFile();
    await waitFor(() => expect(b.count("pack_choose")).toBe(1));
    await act(async () => {});
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("while the file dialog is open the menu says it waits and does not open", async () => {
    const gate = deferred();
    const b = await show((b) => {
      b.chooseGate = gate.promise;
    });
    await chooseFile();
    await waitFor(() => expect(b.count("pack_choose")).toBe(1));
    await waitFor(() => expect(screen.queryByRole("menu")).toBeNull());
    expect(importButton().getAttribute("aria-disabled")).toBe("true");
    expect(importButton().textContent).toBe("Choosing file…");
    fireEvent.click(importButton());
    await act(async () => {});
    expect(screen.queryByRole("menu")).toBeNull();
    gate.resolve();
    await waitFor(() => expect(importButton().textContent).toBe("Import"));
    expect(b.count("pack_choose")).toBe(1);
  });

  it("the preview names the pack, its versions, loader, files and size", async () => {
    const b = await show((b) => {
      b.pack = { kind: "preview", preview: preview() };
    });
    const d = await openPreview(b);
    expect(within(d).getByRole("heading", { name: "Import modpack" })).toBeTruthy();
    expect(within(d).getByText("Test Pack")).toBeTruthy();
    expect(within(d).getByText("1.0.0")).toBeTruthy();
    expect(within(d).getByText("1.21.11")).toBeTruthy();
    expect(within(d).getByText("Fabric 0.16.10")).toBeTruthy();
    expect(
      within(d).getByText((_, el) => el?.tagName === "BDI" && el.textContent === "3 files, 5 MB"),
    ).toBeTruthy();
    expect(within(d).queryByText(/without platform origin/)).toBeNull();
  });

  it("warns about jars without platform origin and lists them as plain text", async () => {
    const b = await show((b) => {
      b.pack = {
        kind: "preview",
        preview: preview({ overrideJars: ["mods/extra.jar", "mods/<b>x</b>.jar"] }),
      };
    });
    const d = await openPreview(b);
    expect(within(d).getByText("2 files without platform origin")).toBeTruthy();
    expect(within(d).getByText(/cannot check where they come from/)).toBeTruthy();
    expect(within(d).getByText("mods/<b>x</b>.jar")).toBeTruthy();
    expect(d.querySelector("b")).toBeNull();
  });

  it("optional files are on by default and can be left out", async () => {
    const b = await show((b) => {
      b.pack = {
        kind: "preview",
        preview: preview({
          optionalFiles: ["mods/a.jar", "mods/b.jar"],
          skippedServerOnly: ["mods/server.jar"],
        }),
      };
    });
    const d = await openPreview(b);
    expect(within(d).getByText("1 file only for servers is left out.")).toBeTruthy();
    const a = within(d).getByRole("checkbox", { name: "mods/a.jar" });
    expect(a.getAttribute("aria-checked")).toBe("true");
    fireEvent.click(a);
    fireEvent.click(within(d).getByRole("button", { name: "Import" }));
    await waitFor(() => expect(b.count("pack_install")).toBe(1));
    expect(b.of("pack_install")[0].includeOptional).toEqual(["mods/b.jar"]);
  });

  it("imports once, shows progress, then selects and focuses the new instance", async () => {
    const b = await show((b) => {
      b.pack = { kind: "preview", preview: preview() };
    });
    const d = await openPreview(b);
    const go = within(d).getByRole("button", { name: "Import" });
    expect(go.getAttribute("data-variant")).toBe("primary");
    fireEvent.click(go);
    fireEvent.click(go);
    await waitFor(() => expect(b.count("pack_install")).toBe(1));
    expect(b.of("pack_install")[0].previewId).toBe("pv1");
    act(() => {
      b.import().onmessage?.({ event: "started", data: { op: 5 } });
      b.import().onmessage?.({ event: "downloading", data: { count: 3 } });
    });
    expect(within(dialog()).getByText("Downloading files")).toBeTruthy();
    expect(within(dialog()).getByText("3 files")).toBeTruthy();
    const made = instance("test-pack", { name: "Test Pack" });
    b.instances = [...b.instances, made];
    act(() => b.import().onmessage?.({ event: "imported", data: { instance: made } }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(toast).toHaveBeenCalledWith("⁨Test Pack⁩ imported");
    expect(b.of("instance_select")).toEqual([{ id: "test-pack" }]);
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("data-instance-row")).toBe("test-pack"),
    );
    expect(b.count("pack_discard")).toBe(0);
  });

  it("cancel during the import stops it and closes the dialog", async () => {
    const b = await show((b) => {
      b.pack = { kind: "preview", preview: preview() };
    });
    const d = await openPreview(b);
    fireEvent.click(within(d).getByRole("button", { name: "Import" }));
    await waitFor(() => expect(b.count("pack_install")).toBe(1));
    act(() => b.import().onmessage?.({ event: "started", data: { op: 6 } }));
    fireEvent.click(within(dialog()).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(b.of("pack_cancel")).toEqual([{ op: 6 }]));
    act(() => b.import().onmessage?.({ event: "cancelled" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("closing the preview without importing forgets it in the backend", async () => {
    const b = await show((b) => {
      b.pack = { kind: "preview", preview: preview() };
    });
    const d = await openPreview(b);
    fireEvent.click(within(d).getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(b.of("pack_discard")).toEqual([{ previewId: "pv1" }]);
  });

  it.each([
    ["packInvalid", {}, "The modpack cannot be read"],
    ["packTooLarge", {}, "The modpack is too large"],
    ["packUnsupportedLoader", { name: "liteloader" }, "The modpack needs liteloader"],
  ] as const)(
    "a file that is refused (%s) says why where the button is",
    async (code, params, title) => {
      const b = await show((b) => {
        b.chooseFails = err(code, params);
      });
      await chooseFile();
      expect(await screen.findByText(title)).toBeTruthy();
      expect(screen.queryByRole("dialog")).toBeNull();
      b.chooseFails = null;
      fireEvent.click(screen.getByRole("button", { name: "Choose another file" }));
      await waitFor(() => expect(b.count("pack_choose")).toBe(2));
    },
  );

  it("a failed import shows its error in the dialog, with the host", async () => {
    const b = await show((b) => {
      b.pack = { kind: "preview", preview: preview() };
    });
    const d = await openPreview(b);
    fireEvent.click(within(d).getByRole("button", { name: "Import" }));
    await waitFor(() => expect(b.count("pack_install")).toBe(1));
    act(() => {
      b.import().onmessage?.({ event: "started", data: { op: 1 } });
      b.import().onmessage?.({
        event: "failed",
        data: { error: err("packHostRefused", { host: "evil.example" }) },
      });
    });
    expect(
      await within(dialog()).findByText("The modpack wants a file from evil.example"),
    ).toBeTruthy();
    // The preview is used up: closing is the only way on.
    expect(within(dialog()).queryByRole("button", { name: "Import" })).toBeNull();
    fireEvent.click(within(dialog()).getAllByRole("button", { name: "Close" }).at(-1)!);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(b.count("pack_discard")).toBe(0);
  });

  it("a pending quit makes Import modpack inert with its reason", async () => {
    useApp.setState({ quitAsked: 1 });
    const b = await show();
    expect(importButton().getAttribute("aria-disabled")).toBe("true");
    const reason = importButton().getAttribute("aria-describedby");
    expect(document.getElementById(reason!)?.textContent).toBe(
      "Hengst Client is closing. Nothing can be changed now.",
    );
    fireEvent.click(importButton());
    await act(async () => {});
    expect(screen.queryByRole("menu")).toBeNull();
    expect(b.count("pack_choose")).toBe(0);
  });

  it("the narrow layout shows Import as an icon with its name", async () => {
    window.matchMedia = ((query: string) => ({
      matches: query === "(width < 880px)",
      media: query,
      addEventListener: () => {},
      removeEventListener: () => {},
    })) as unknown as typeof window.matchMedia;
    try {
      await show();
      expect(importButton().getAttribute("aria-label")).toBe("Import");
      expect(importButton().textContent).toBe("");
    } finally {
      delete (window as { matchMedia?: unknown }).matchMedia;
    }
  });
});
