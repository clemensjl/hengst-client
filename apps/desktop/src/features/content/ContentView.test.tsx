import { clearMocks } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { VirtuosoMockContext } from "react-virtuoso";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { initI18n } from "@/i18n";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import { useApp } from "@/stores/app";
import { contentBackend, err, fabric, hit, instance, item, version } from "@/test/contentBackend";
import { watchAnnouncements } from "@/test/liveRegion";
import { ContentView } from "./ContentView";
import { useContent } from "./contentStore";

vi.mock("sonner", () => ({ toast: vi.fn(), Toaster: () => null }));

const app = useApp.getState();
const content = useContent.getState();
beforeEach(() => {
  initI18n("en", "en-US");
  useApp.setState(app, true);
  useContent.setState(content, true);
  vi.mocked(toast).mockClear();
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(async () => {
  vi.useRealTimers();
  cleanup();
  clearMocks();
  await new Promise((r) => setTimeout(r, 30));
});

function show(list?: InstanceDto[]) {
  const b = contentBackend(list);
  render(
    <VirtuosoMockContext.Provider value={{ viewportHeight: 600, itemHeight: 64 }}>
      <TooltipProvider delay={0}>
        <ContentView />
      </TooltipProvider>
    </VirtuosoMockContext.Provider>,
  );
  return b;
}

const discover = async () => {
  fireEvent.click(await screen.findByRole("radio", { name: "Discover" }));
  return screen.findByRole("list", { name: "Search results" });
};
const dialog = () => screen.getByRole("dialog");

describe("ContentView states", () => {
  it("without an instance it sends the user to Instances", async () => {
    show([]);
    expect(await screen.findByRole("heading", { name: "No instances yet" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Open Instances" }));
    expect(useApp.getState().view).toBe("instances");
  });

  it("an instance without a loader says so and offers no search", async () => {
    show([instance("vanilla", { selected: true })]);
    expect(
      await screen.findByRole("heading", { name: "This instance has no loader" }),
    ).toBeTruthy();
    expect(screen.queryByRole("radio", { name: "Discover" })).toBeNull();
  });

  it("the installed list is empty with one way on", async () => {
    show();
    expect(await screen.findByRole("heading", { name: "No mods yet" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Discover mods" }));
    expect(await screen.findByRole("list", { name: "Search results" })).toBeTruthy();
  });

  it("a list that cannot be read shows an error with Try again", async () => {
    const b = contentBackend();
    b.listFails = err("fileSystem");
    render(
      <TooltipProvider>
        <ContentView />
      </TooltipProvider>,
    );
    expect(await screen.findByText("A file could not be read or written")).toBeTruthy();
    b.listFails = null;
    b.installed = [item("a.jar")];
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("list", { name: "Installed mods" })).toBeTruthy();
  });

  it("follows the app's selection when it changed while the view was away", async () => {
    const b = show([fabric("old", { selected: true }), fabric("pack")]);
    await screen.findByRole("heading", { name: "No mods yet" });
    const trigger = () => document.querySelector('[data-slot="content-instance"]')!;
    expect(trigger().textContent).toContain("old");
    cleanup();
    // An import selects the new instance, and it is played from the start page.
    b.instances = [fabric("old"), fabric("pack", { selected: true })];
    await act(() => useApp.getState().loadInstances());
    render(
      <TooltipProvider>
        <ContentView />
      </TooltipProvider>,
    );
    await waitFor(() => expect(trigger().textContent).toContain("pack"));
    await waitFor(() => expect(b.of("content_list").at(-1)).toEqual({ instance: "pack" }));
  });

  it("a choice made in the view stays while the app's selection does not change", async () => {
    show([fabric("first", { selected: true }), fabric("second")]);
    await screen.findByRole("heading", { name: "No mods yet" });
    const trigger = () => document.querySelector('[data-slot="content-instance"]')!;
    fireEvent.click(trigger());
    const second = await screen.findByRole("option", { name: "second" });
    fireEvent.pointerDown(second);
    fireEvent.mouseDown(second);
    fireEvent.pointerUp(second);
    fireEvent.mouseUp(second);
    fireEvent.click(second);
    await waitFor(() => expect(trigger().textContent).toContain("second"));
    cleanup();
    render(
      <TooltipProvider>
        <ContentView />
      </TooltipProvider>,
    );
    await screen.findByRole("heading", { name: "No mods yet" });
    expect(trigger().textContent).toContain("second");
  });

  it("shows the instance's game version and loader, fixed", async () => {
    show();
    await discover();
    expect(screen.getByText("Mods for 1.21.11 with Fabric 0.17.3")).toBeTruthy();
  });
});

describe("Installed", () => {
  it("names each file's source and marks a missing one", async () => {
    const b = contentBackend();
    b.installed = [
      item("sodium.jar", { title: "Sodium" }),
      item("hand.jar", { origin: "manual", provider: null, title: null }),
      item("gone.jar", { missing: true, title: "Gone" }),
      item("pk.jar", { provider: "pack", title: "From pack" }),
      item("hengst-mod-0.9.0+1.21.11.jar", { provider: "companion", title: "Hengst" }),
    ];
    render(
      <TooltipProvider>
        <ContentView />
      </TooltipProvider>,
    );
    const list = await screen.findByRole("list", { name: "Installed mods" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows[0].textContent).toContain("Modrinth");
    expect(rows[1].textContent).toContain("Added by hand");
    expect(rows[1].textContent).toContain("hand.jar");
    expect(rows[2].textContent).toContain("File missing");
    expect(rows[3].textContent).toContain("From a modpack");
    expect(rows[4].textContent).toContain("Hengst Client");
  });

  it("a mod added by hand shows its file name once", async () => {
    const b = contentBackend();
    b.installed = [
      item("sodium.jar", { title: "Sodium" }),
      item("hand.jar", { origin: "manual", provider: null, title: null }),
    ];
    render(
      <TooltipProvider>
        <ContentView />
      </TooltipProvider>,
    );
    const list = await screen.findByRole("list", { name: "Installed mods" });
    const [platform, hand] = within(list).getAllByRole("listitem");
    expect(within(platform).getByText("Sodium")).toBeTruthy();
    expect(within(platform).getByText("sodium.jar")).toBeTruthy();
    expect(within(hand).getAllByText("hand.jar")).toHaveLength(1);
  });

  it("the switch turns a mod off once per click and the list follows", async () => {
    const b = contentBackend();
    b.installed = [item("sodium.jar", { title: "Sodium" })];
    render(
      <TooltipProvider>
        <ContentView />
      </TooltipProvider>,
    );
    const sw = await screen.findByRole("switch", { name: "Sodium active" });
    fireEvent.click(sw);
    fireEvent.click(sw);
    await waitFor(() => expect(b.count("content_set_enabled")).toBe(1));
    expect(b.of("content_set_enabled")[0]).toEqual({
      instance: "mods",
      file: "sodium.jar",
      enabled: false,
    });
    await waitFor(() => expect(sw.getAttribute("aria-checked")).toBe("false"));
  });

  it("remove asks first, names the Recycle Bin, and moves focus to the next row", async () => {
    const b = contentBackend();
    b.installed = [item("a.jar", { title: "Alpha" }), item("b.jar", { title: "Beta" })];
    b.dependents = ["Gamma"];
    render(
      <TooltipProvider>
        <ContentView />
      </TooltipProvider>,
    );
    fireEvent.click(await screen.findByRole("button", { name: "Actions for Alpha" }));
    fireEvent.click(await screen.findByRole("menuitem", { name: "Remove" }));
    const confirm = await screen.findByRole("alertdialog");
    expect(within(confirm).getByText(/moved to the Recycle Bin/)).toBeTruthy();
    // The safe button has the focus.
    await waitFor(() => expect(document.activeElement?.textContent).toBe("Keep"));
    fireEvent.click(within(confirm).getByRole("button", { name: "Move to Recycle Bin" }));
    fireEvent.click(within(confirm).getByRole("button", { name: /Mov/ }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(b.count("content_remove")).toBe(1);
    expect(b.of("content_remove")[0]).toEqual({ instance: "mods", files: ["a.jar"] });
    expect(toast).toHaveBeenCalledWith("⁨Alpha⁩ is in the Recycle Bin");
    expect(screen.getByText(/These mods needed/).textContent).toContain("Gamma");
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("aria-label")).toBe("Actions for Beta"),
    );
  });

  it("finds updates and applies all of them with progress", async () => {
    const b = contentBackend();
    b.installed = [item("a.jar", { title: "Alpha" })];
    b.candidates = [
      {
        fileName: "a.jar",
        provider: "modrinth",
        fromVersion: "1",
        toVersion: "2",
        toName: "Alpha 2",
        toFileName: "a2.jar",
        size: 9,
      },
    ];
    render(
      <TooltipProvider>
        <ContentView />
      </TooltipProvider>,
    );
    const live = watchAnnouncements();
    fireEvent.click(await screen.findByRole("button", { name: "Check for updates" }));
    const all = await screen.findByRole("button", { name: "Update all (1)" });
    expect(all.getAttribute("data-variant")).toBe("primary");
    expect(live.announced()).toContain("1 update available.");
    fireEvent.click(all);
    fireEvent.click(all);
    await waitFor(() => expect(b.count("content_updates_apply")).toBe(1));
    act(() => {
      b.update().onmessage?.({ event: "started", data: { op: 4 } });
      b.update().onmessage?.({ event: "downloading", data: { count: 1 } });
    });
    expect(screen.getByText("Downloading files")).toBeTruthy();
    expect(screen.getByText("1 file")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(b.of("content_cancel")).toEqual([{ op: 4 }]));
    act(() =>
      b
        .update()
        .onmessage?.({ event: "updated", data: { results: [{ fileName: "a.jar", error: null }] } }),
    );
    expect(toast).toHaveBeenCalledWith("1 mod updated");
    live.stop();
  });

  it("no updates says so in a status that was there before", async () => {
    const b = contentBackend();
    b.installed = [item("a.jar")];
    render(
      <TooltipProvider>
        <ContentView />
      </TooltipProvider>,
    );
    const live = watchAnnouncements();
    fireEvent.click(await screen.findByRole("button", { name: "Check for updates" }));
    await waitFor(() => expect(live.announced()).toContain("All mods are up to date."));
    live.stop();
  });

  it("500 mods stay one list without breaking (virtualized)", async () => {
    const b = contentBackend();
    b.installed = Array.from({ length: 500 }, (_, i) => item(`m${i}.jar`, { title: `Mod ${i}` }));
    render(
      <VirtuosoMockContext.Provider value={{ viewportHeight: 600, itemHeight: 64 }}>
        <TooltipProvider>
          <ContentView />
        </TooltipProvider>
      </VirtuosoMockContext.Provider>,
    );
    const list = await screen.findByRole("list", { name: "Installed mods" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows.length).toBeGreaterThan(0);
    expect(rows.length).toBeLessThan(500);
  });
});

describe("a running instance", () => {
  it("locks every change and says why, browsing stays", async () => {
    const b = contentBackend();
    b.installed = [item("a.jar", { title: "Alpha" })];
    useApp.setState({ activeInstance: "mods" });
    render(
      <TooltipProvider>
        <ContentView />
      </TooltipProvider>,
    );
    const reason = await screen.findByText(/is running\. Stop the game to change its mods\./);
    const sw = await screen.findByRole("switch", { name: "Alpha active" });
    expect(sw.getAttribute("aria-describedby")).toBe(reason.id);
    fireEvent.click(sw);
    const check = screen.getByRole("button", { name: "Check for updates" });
    expect(check.getAttribute("aria-disabled")).toBe("true");
    expect(check.getAttribute("aria-describedby")).toBe(reason.id);
    await discover();
    const install = await screen.findByRole("button", { name: "Install Sodium" });
    expect(install.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(install);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(b.count("content_set_enabled")).toBe(0);
  });

  it("a pending quit locks changes too", async () => {
    const b = contentBackend();
    b.installed = [item("a.jar", { title: "Alpha" })];
    useApp.setState({ quitAsked: 1 });
    render(
      <TooltipProvider>
        <ContentView />
      </TooltipProvider>,
    );
    expect(
      await screen.findByText("Hengst Client is closing. Nothing can be changed now."),
    ).toBeTruthy();
    expect(
      screen.getByRole("button", { name: "Check for updates" }).getAttribute("aria-disabled"),
    ).toBe("true");
  });
});

describe("Discover", () => {
  it("waits 300 ms after typing before it searches", async () => {
    const b = show();
    await discover();
    await waitFor(() => expect(b.count("content_search")).toBe(1));
    vi.useFakeTimers();
    const field = screen.getByRole("searchbox", { name: "Search mods" });
    fireEvent.change(field, { target: { value: "s" } });
    fireEvent.change(field, { target: { value: "so" } });
    fireEvent.change(field, { target: { value: "sod" } });
    await act(async () => vi.advanceTimersByTime(299));
    expect(b.count("content_search")).toBe(1);
    await act(async () => vi.advanceTimersByTime(1));
    vi.useRealTimers();
    await waitFor(() => expect(b.count("content_search")).toBe(2));
    expect((b.of("content_search")[1].query as { text: string }).text).toBe("sod");
  });

  it("CurseForge without a key shows the hint, not an error", async () => {
    show();
    await discover();
    fireEvent.click(screen.getByRole("radio", { name: "CurseForge" }));
    expect(await screen.findByText("CurseForge is not available in this build")).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("zero results name the query", async () => {
    const b = show();
    await discover();
    fireEvent.change(screen.getByRole("searchbox", { name: "Search mods" }), {
      target: { value: "none" },
    });
    fireEvent.keyDown(screen.getByRole("searchbox", { name: "Search mods" }), { key: "Enter" });
    expect(await screen.findByText("No mods match “⁨none⁩”")).toBeTruthy();
    expect(b.count("content_search")).toBeGreaterThan(1);
  });

  it("an offline search shows the error with Try again", async () => {
    const b = contentBackend();
    b.searchFails = err("offline");
    render(
      <TooltipProvider>
        <ContentView />
      </TooltipProvider>,
    );
    fireEvent.click(await screen.findByRole("radio", { name: "Discover" }));
    expect(await screen.findByRole("alert")).toBeTruthy();
    b.searchFails = null;
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByRole("list", { name: "Search results" })).toBeTruthy();
  });

  it("titles render as plain isolated text, however long or strange", async () => {
    const b = contentBackend();
    const long = "W".repeat(200);
    b.search = () => ({
      kind: "results",
      page: {
        hits: [
          hit("A", long),
          hit("B", "<b>bold</b>‮evil", { summary: "<img src=x onerror=alert(1)>" }),
        ],
        total: 2,
        offset: 0,
      },
    });
    render(
      <TooltipProvider>
        <ContentView />
      </TooltipProvider>,
    );
    const list = await discover();
    const title = await within(list).findByText(long);
    expect(title.tagName).toBe("BDI");
    expect(within(list).getByText("<b>bold</b>evil")).toBeTruthy();
    expect(list.querySelector("img, b")).toBeNull();
    expect(within(list).getByText("<img src=x onerror=alert(1)>")).toBeTruthy();
  });

  it("install shows the plan with its dependency, installs once and reports success", async () => {
    const b = show();
    await discover();
    fireEvent.click(await screen.findByRole("button", { name: "Install Sodium" }));
    await waitFor(() => expect(dialog()).toBeTruthy());
    expect(within(dialog()).getByRole("heading", { name: "Install ⁨Sodium⁩" })).toBeTruthy();
    await within(dialog()).findByText("Fabric API");
    expect(within(dialog()).getByText("Dependency")).toBeTruthy();
    // The size carries a non-breaking space before its unit (DESIGN.md 3.3).
    expect(
      within(dialog()).getByText((_, el) => el?.textContent === "2 files, 3 KB in total"),
    ).toBeTruthy();
    const go = within(dialog()).getByRole("button", { name: "Install" });
    expect(go.getAttribute("data-variant")).toBe("primary");
    fireEvent.click(go);
    fireEvent.click(go);
    await waitFor(() => expect(b.count("content_install")).toBe(1));
    expect(b.of("content_install")[0].planId).toBe("plan-V2");
    act(() => {
      b.install().onmessage?.({ event: "started", data: { op: 9 } });
      b.install().onmessage?.({ event: "downloading", data: { count: 2 } });
    });
    expect(within(dialog()).getByText("2 files")).toBeTruthy();
    act(() =>
      b
        .install()
        .onmessage?.({ event: "installed", data: { files: ["V2.jar", "fabric-api.jar"] } }),
    );
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(toast).toHaveBeenCalledWith("⁨Sodium⁩ installed");
  });

  it("the version select shows the chosen version, the newest first", async () => {
    show();
    await discover();
    fireEvent.click(await screen.findByRole("button", { name: "Install Sodium" }));
    await within(dialog()).findByText("Fabric API");
    const select = within(dialog()).getByRole("combobox", { name: /Version/ });
    await waitFor(() => expect(select.textContent).toContain("Version V2"));
  });

  it("another version plans again", async () => {
    const b = show();
    await discover();
    fireEvent.click(await screen.findByRole("button", { name: "Install Sodium" }));
    await within(dialog()).findByText("Fabric API");
    fireEvent.click(within(dialog()).getByRole("combobox", { name: /Version/ }));
    const old = await screen.findByRole("option", { name: "Version V1 (old)" });
    fireEvent.pointerDown(old);
    fireEvent.mouseDown(old);
    fireEvent.pointerUp(old);
    fireEvent.mouseUp(old);
    fireEvent.click(old);
    await waitFor(() =>
      expect(b.of("content_plan_install").map((a) => a.version)).toEqual(["V2", "V1"]),
    );
  });

  it("a blocked CurseForge file offers the project page instead of installing", async () => {
    const b = show();
    b.search = (_p, q) => ({
      kind: "results",
      page: {
        hits: [hit("CF1", "Blocked", { provider: "curseForge", slug: "blocked-mod" })],
        total: 1,
        offset: q.offset,
      },
    });
    b.versions = [version("F1", { provider: "curseForge", blocked: true })];
    await discover();
    fireEvent.click(screen.getByRole("radio", { name: "CurseForge" }));
    fireEvent.click(await screen.findByRole("button", { name: "Install Blocked" }));
    expect(await within(dialog()).findByText("Only downloadable on CurseForge")).toBeTruthy();
    expect(b.count("content_plan_install")).toBe(0);
    const go = within(dialog()).getByRole("button", { name: "Install" });
    expect(go.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(within(dialog()).getByRole("button", { name: /Open on CurseForge/ }));
    await waitFor(() =>
      expect(b.of("open_url")).toEqual([
        { target: { projectPage: { provider: "curseForge", slug: "blocked-mod" } } },
      ]),
    );
  });

  it("a failed install shows the error in the dialog and keeps it open", async () => {
    const b = show();
    await discover();
    fireEvent.click(await screen.findByRole("button", { name: "Install Sodium" }));
    await within(dialog()).findByText("Fabric API");
    fireEvent.click(within(dialog()).getByRole("button", { name: "Install" }));
    await waitFor(() => expect(b.count("content_install")).toBe(1));
    act(() => {
      b.install().onmessage?.({ event: "started", data: { op: 1 } });
      b.install().onmessage?.({ event: "failed", data: { error: err("checksumMismatch") } });
    });
    expect(await within(dialog()).findByRole("alert")).toBeTruthy();
    expect(screen.getByRole("dialog")).toBeTruthy();
  });
});
