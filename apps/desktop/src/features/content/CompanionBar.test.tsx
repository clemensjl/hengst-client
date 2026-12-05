import { clearMocks } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { VirtuosoMockContext } from "react-virtuoso";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { initI18n } from "@/i18n";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import { useApp } from "@/stores/app";
import { contentBackend, err, item } from "@/test/contentBackend";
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
  cleanup();
  clearMocks();
  await new Promise((r) => setTimeout(r, 30));
});

function show(
  list?: InstanceDto[],
  tune: (b: ReturnType<typeof contentBackend>) => void = () => {},
) {
  const b = contentBackend(list);
  tune(b);
  render(
    <VirtuosoMockContext.Provider value={{ viewportHeight: 600, itemHeight: 64 }}>
      <TooltipProvider delay={0}>
        <ContentView />
      </TooltipProvider>
    </VirtuosoMockContext.Provider>,
  );
  return b;
}

const available = (b: ReturnType<typeof contentBackend>) => {
  b.companionStatus = () => ({ kind: "available" });
};
const addButton = () => screen.findByRole("button", { name: "Add Hengst mod…" });
const dialog = () => screen.getByRole("dialog");
const primary = () =>
  within(dialog())
    .getAllByRole("button")
    .find((b) => b.getAttribute("data-variant") === "primary")!;
const plain = (s: string | null) => (s ?? "").replace(/[⁦-⁩]/g, "");

describe("Hengst mod line in Content", () => {
  it("unsupported, installed, switched off and update show no line", async () => {
    for (const status of [
      { kind: "unsupported" as const },
      { kind: "installed" as const, version: "0.1.0", enabled: true },
      { kind: "installed" as const, version: "0.1.0", enabled: false },
      { kind: "updateAvailable" as const, from: "0.1.0", to: "0.2.0" },
    ]) {
      const b = show(undefined, (b) => {
        b.companionStatus = () => status;
      });
      await waitFor(() => expect(b.count("companion_status")).toBe(1));
      await act(async () => {});
      expect(screen.queryByText("Hengst mod: not installed")).toBeNull();
      expect(screen.queryByRole("button", { name: "Add Hengst mod…" })).toBeNull();
      cleanup();
      clearMocks();
    }
  });

  it("available: the line, and the dialog plans, installs plan by plan and closes", async () => {
    const b = show(undefined, available);
    expect(await screen.findByText("Hengst mod: not installed")).toBeTruthy();
    // Nothing is planned or installed before the click.
    expect(b.count("companion_plan")).toBe(0);
    fireEvent.click(await addButton());
    expect(
      await screen.findByRole("heading", {
        name: (n) => plain(n) === "Add the Hengst mod to mods",
      }),
    ).toBeTruthy();
    expect(await within(dialog()).findByText("Hengst")).toBeTruthy();
    expect(within(dialog()).getByText("Fabric API")).toBeTruthy();
    expect(b.of("companion_plan")).toEqual([{ instance: "mods" }]);
    expect(b.count("content_install")).toBe(0);
    fireEvent.click(primary());
    fireEvent.click(primary());
    await waitFor(() => expect(b.count("content_install")).toBe(1));
    expect(primary().textContent).toBe("Installing…");
    act(() => b.install().onmessage?.({ event: "installed", data: { files: [] } }));
    await waitFor(() => expect(b.count("content_install")).toBe(2));
    b.companionStatus = () => ({ kind: "installed", version: "0.1.0", enabled: true });
    act(() => b.install().onmessage?.({ event: "installed", data: { files: [] } }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(b.of("content_install").map((a) => a.planId)).toEqual([
      "plan-modrinth",
      "plan-companion",
    ]);
    expect(toast).toHaveBeenCalledWith("Hengst mod installed");
    await waitFor(() => expect(screen.queryByText("Hengst mod: not installed")).toBeNull());
  });

  it("a mod added by hand refuses the plan with its own message", async () => {
    show(undefined, (b) => {
      available(b);
      b.companionPlan = () => {
        throw err("companionManualCopy", { file: "hengst-mod-0.0.9+1.21.11.jar" });
      };
    });
    fireEvent.click(await addButton());
    expect(
      await within(dialog()).findByText(
        "hengst-mod-0.0.9+1.21.11.jar is already in the mods folder",
      ),
    ).toBeTruthy();
    expect(dialog().textContent).toContain("A Hengst mod was added by hand.");
    expect(primary().getAttribute("aria-disabled")).toBe("true");
  });

  it("a failed install keeps the dialog, says why and plans again", async () => {
    const b = show(undefined, available);
    fireEvent.click(await addButton());
    await within(dialog()).findByText("Hengst");
    fireEvent.click(primary());
    await waitFor(() => expect(b.count("content_install")).toBe(1));
    act(() =>
      b.install().onmessage?.({ event: "failed", data: { error: err("checksumMismatch") } }),
    );
    await waitFor(() => expect(b.count("companion_plan")).toBe(2));
    expect(screen.getByRole("dialog")).toBeTruthy();
    expect(document.querySelector('[role="alert"]')).not.toBeNull();
    await waitFor(() => expect(primary().getAttribute("aria-disabled")).toBeNull());
  });

  it("is inert while the instance's game runs, and says why", async () => {
    useApp.setState({ activeInstance: "mods" });
    show(undefined, available);
    const button = await addButton();
    expect(button.getAttribute("aria-disabled")).toBe("true");
    expect(button.getAttribute("aria-describedby")).toBe("content-lock-reason");
    fireEvent.click(button);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("a failed read says so with Try again", async () => {
    let fail = true;
    show(undefined, (b) => {
      b.profiles = () => ({ range: null, available: ["vanilla"], current: null });
      b.companionStatus = () => {
        if (fail) throw err("internal");
        return { kind: "available" };
      };
    });
    expect(await screen.findByText("The Hengst mod's state could not be read.")).toBeTruthy();
    fail = false;
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Hengst mod: not installed")).toBeTruthy();
  });

  it("the jar's row names Hengst Client as its source", async () => {
    show(undefined, (b) => {
      b.installed = [
        item("hengst-mod-0.1.0+1.21.11.jar", {
          provider: "companion",
          title: "Hengst",
          projectId: "hengst",
          versionId: "0.1.0",
        }),
      ];
    });
    const list = await screen.findByRole("list", { name: "Installed mods" });
    expect(within(list).getByText("Hengst")).toBeTruthy();
    expect(within(list).getByText("Hengst Client")).toBeTruthy();
  });

  it("German texts", async () => {
    initI18n("de", "de-AT");
    show(undefined, available);
    expect(await screen.findByText("Hengst-Mod: nicht installiert")).toBeTruthy();
    expect(await screen.findByRole("button", { name: "Hengst-Mod hinzufügen…" })).toBeTruthy();
  });
});
