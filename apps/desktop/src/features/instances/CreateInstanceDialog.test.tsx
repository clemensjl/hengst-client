import { clearMocks } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { toast } from "sonner";
import { StrictMode } from "react";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { initI18n } from "@/i18n";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import { useApp } from "@/stores/app";
import { deferred, err, instance, instancesBackend } from "@/test/instancesBackend";
import { InstancesHeaderAction, InstancesView } from "./InstancesView";

vi.mock("sonner", () => ({ toast: vi.fn(), Toaster: () => null }));

// The view loads the dialog with React.lazy. Loaded cold, the first test spent most of its 1 s
// `findByRole("dialog")` on the import under load; loaded here, `lazy` resolves at once.
beforeAll(async () => {
  await import("./CreateInstanceDialog");
});

const initial = useApp.getState();
beforeEach(() => {
  initI18n("en", "en-US");
  useApp.setState(initial, true);
  vi.mocked(toast).mockClear();
  Element.prototype.scrollIntoView = vi.fn();
});
afterEach(async () => {
  cleanup();
  clearMocks();
  await new Promise((resolve) => setTimeout(resolve, 30));
});

/** The view with the dialog, the list loaded; the dialog opened unless `open` is false. */
async function setup(
  list: InstanceDto[] = [instance("x", { name: "Existing" })],
  tune: (b: ReturnType<typeof instancesBackend>) => void = () => {},
  open = true,
) {
  const backend = instancesBackend(list);
  tune(backend);
  render(
    <TooltipProvider delay={0}>
      <InstancesHeaderAction />
      <InstancesView />
    </TooltipProvider>,
  );
  await waitFor(() => expect(useApp.getState().instances.status).toBe("ready"));
  if (open) await openDialog();
  return backend;
}

async function openDialog() {
  act(() => useApp.getState().openCreate());
  await screen.findByRole("dialog");
}

const dialog = () => screen.getByRole("dialog");
const versionTrigger = () => within(dialog()).getByRole("combobox", { name: /Game version/ });
const createButton = () =>
  within(dialog())
    .getAllByRole("button")
    .find((b) => b.getAttribute("data-variant") === "primary")!;
const nameField = () => within(dialog()).getByRole("textbox", { name: "Name" });
const loaderVersionTrigger = () =>
  within(dialog()).getByRole("combobox", { name: /Loader version/ });
/** Waits until the version list is there (the trigger shows the latest release). */
const versionsLoaded = () => waitFor(() => expect(versionTrigger().textContent).toBe("1.21.11"));

async function chooseVersion(id: string, search?: string) {
  fireEvent.click(versionTrigger());
  const input = await screen.findByPlaceholderText("Search");
  if (search !== undefined) fireEvent.change(input, { target: { value: search } });
  fireEvent.click(await screen.findByRole("option", { name: new RegExp(`^${escape(id)}`) }));
  await waitFor(() => expect(versionTrigger().textContent).toBe(id));
}
const escape = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

async function chooseLoader(name: string) {
  fireEvent.click(within(dialog()).getByRole("radio", { name }));
  await waitFor(() =>
    expect(within(dialog()).getByRole("radio", { name }).getAttribute("aria-checked")).toBe("true"),
  );
}

describe("CreateInstanceDialog", () => {
  it("double_submit_creates_one_instance", async () => {
    const gate = deferred();
    const backend = await setup(undefined, (b) => (b.createGate = gate.promise));
    await versionsLoaded();
    fireEvent.click(createButton());
    fireEvent.click(createButton());
    await waitFor(() => expect(createButton().textContent).toBe("Creating…"));
    expect(createButton().getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(createButton());
    gate.resolve();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(backend.count("instance_create")).toBe(1);
  });

  it("preselects the recommended loader version", async () => {
    await setup(undefined, (b) => {
      b.loaderVersions = () => ({
        versions: [
          { id: "0.18.0-beta.1", stable: false },
          { id: "0.17.3", stable: true },
          { id: "0.17.2", stable: true },
        ],
        recommended: "0.17.3",
      });
    });
    await versionsLoaded();
    await chooseLoader("Fabric");
    await waitFor(() => expect(loaderVersionTrigger().textContent).toContain("0.17.3"));
    fireEvent.click(loaderVersionTrigger());
    const options = await screen.findAllByRole("option");
    expect(options.map((o) => o.textContent)).toEqual([
      "0.18.0-beta.1Unstable",
      "0.17.3Recommended",
      "0.17.2",
    ]);
    expect(options[1].getAttribute("aria-selected")).toBe("true");
  });

  it("sends only the slug and the version to instance_create", async () => {
    const backend = await setup();
    await versionsLoaded();
    await chooseVersion("1.8.9");
    await chooseLoader("Legacy Fabric");
    await waitFor(() => expect(loaderVersionTrigger().textContent).toContain("0.17.3"));
    expect(nameField()).toHaveProperty("value", "1.8.9 Legacy Fabric");
    fireEvent.click(createButton());
    await waitFor(() => expect(backend.count("instance_create")).toBe(1));
    expect(backend.of("instance_create")[0]).toEqual({
      req: {
        name: "1.8.9 Legacy Fabric",
        game: "1.8.9",
        loader: { kind: "legacy-fabric", version: "0.17.3" },
      },
    });
    expect(backend.of("loader_versions")).toContainEqual({ kind: "legacy-fabric", game: "1.8.9" });
  });

  it("explains why create is disabled when the loader has no builds", async () => {
    const backend = await setup(undefined, (b) => {
      b.loaderVersions = (_kind, game) => {
        throw err("noLoaderVersions", { loader: "NeoForge", game, hint: "neoForgeStartsAt1201" });
      };
    });
    await versionsLoaded();
    await chooseLoader("NeoForge");
    const hint = await within(dialog()).findByText("No NeoForge version for 1.21.11");
    expect(dialog().textContent).toContain("NeoForge starts at 1.20.1.");
    const button = createButton();
    expect(button.getAttribute("aria-disabled")).toBe("true");
    const reason = document.getElementById(button.getAttribute("aria-describedby")!)!;
    expect(reason.contains(hint)).toBe(true);
    expect(within(dialog()).queryByRole("combobox", { name: /Loader version/ })).toBeNull();
    fireEvent.click(button);
    await act(async () => {});
    expect(backend.count("instance_create")).toBe(0);
  });

  it("keeps a typed name when the version changes", async () => {
    await setup();
    await versionsLoaded();
    expect(nameField()).toHaveProperty("value", "1.21.11");
    fireEvent.change(nameField(), { target: { value: "Mira_K world" } });
    await chooseVersion("1.20.1");
    await chooseLoader("Forge");
    expect(nameField()).toHaveProperty("value", "Mira_K world");
  });

  it("the name follows the choice until the user edits it", async () => {
    await setup();
    await versionsLoaded();
    await chooseVersion("1.20.1");
    await chooseLoader("Forge");
    expect(nameField()).toHaveProperty("value", "1.20.1 Forge");
  });

  it("keeps inputs after a failed create and shows the error at the form", async () => {
    await setup(undefined, (b) => (b.createFails = err("fileSystem")));
    await versionsLoaded();
    await chooseVersion("1.20.1");
    fireEvent.change(nameField(), { target: { value: "Kept" } });
    fireEvent.click(createButton());
    const panel = await within(dialog()).findByRole("alert");
    const title = within(panel).getByText("A file could not be read or written");
    await waitFor(() => expect(document.activeElement).toBe(title));
    expect(nameField()).toHaveProperty("value", "Kept");
    expect(versionTrigger().textContent).toBe("1.20.1");
    // The panel sits directly above the footer.
    const footer = dialog().querySelector("[data-slot=dialog-footer]")!;
    expect(footer.previousElementSibling?.lastElementChild).toBe(panel);
  });

  it("escape closes and keeps the draft, reopening restores it, a successful create clears it", async () => {
    await setup();
    await versionsLoaded();
    await chooseVersion("1.20.1");
    fireEvent.change(nameField(), { target: { value: "Draft" } });
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await openDialog();
    expect(nameField()).toHaveProperty("value", "Draft");
    expect(versionTrigger().textContent).toBe("1.20.1");
    fireEvent.click(createButton());
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await openDialog();
    await versionsLoaded();
    expect(nameField()).toHaveProperty("value", "1.21.11");
  });

  it("an outside pointer-down does not close the dialog and focus starts on the version trigger", async () => {
    await setup();
    await waitFor(() => expect(document.activeElement).toBe(versionTrigger()));
    const overlay = document.querySelector("[data-slot=dialog-overlay]")!;
    fireEvent.pointerDown(overlay);
    fireEvent.mouseDown(overlay);
    fireEvent.click(overlay);
    await act(async () => {
      await new Promise((r) => setTimeout(r, 50));
    });
    expect(screen.getByRole("dialog")).toBeTruthy();
  });

  it("validates the name: empty gives 'Enter a name.', 65 characters give 'At most 64 characters.', pasted line breaks are removed", async () => {
    const backend = await setup();
    await versionsLoaded();
    fireEvent.change(nameField(), { target: { value: "   " } });
    expect(within(dialog()).queryByText("Enter a name.")).toBeNull();
    fireEvent.blur(nameField());
    expect(within(dialog()).getByText("Enter a name.")).toBeTruthy();
    expect(nameField().getAttribute("aria-invalid")).toBe("true");
    // After the first error it checks on every keystroke.
    fireEvent.change(nameField(), { target: { value: "x".repeat(65) } });
    expect(within(dialog()).getByText("At most 64 characters.")).toBeTruthy();
    expect(within(dialog()).getByText("65/64")).toBeTruthy();
    fireEvent.click(createButton());
    await act(async () => {});
    expect(backend.count("instance_create")).toBe(0);
    // The long name of the brief has 65 characters: one too many.
    fireEvent.change(nameField(), {
      target: { value: "Aleksandra Wiśniewska-Kowalczyks Überlebenswelt mit Freunden 26.3" },
    });
    expect(within(dialog()).getByText("At most 64 characters.")).toBeTruthy();
    // The longest allowed name, with the counter from 80 % of the limit.
    const longest = "Aleksandra Wiśniewska-Kowalczyk Überlebenswelt mit Freunden 26.3";
    expect(Array.from(longest)).toHaveLength(64);
    fireEvent.change(nameField(), { target: { value: longest } });
    expect(within(dialog()).queryByText("At most 64 characters.")).toBeNull();
    expect(within(dialog()).getByText("64/64")).toBeTruthy();
    fireEvent.change(nameField(), { target: { value: "Line one\nline two\r\n" } });
    expect(nameField()).toHaveProperty("value", "Line oneline two");
  });

  // At 1366 × 768 the name's error line lay under the visible part of the dialog (Phase 6).
  it("name_error_scrolls_into_view: the field with its error line is brought into view", async () => {
    await setup();
    await versionsLoaded();
    const scrolled = vi.mocked(Element.prototype.scrollIntoView);
    scrolled.mockClear();
    fireEvent.change(nameField(), { target: { value: "x".repeat(65) } });
    fireEvent.click(createButton());
    await act(async () => {});
    const line = within(dialog()).getByText("At most 64 characters.");
    const targets = scrolled.mock.contexts as Element[];
    expect(targets.some((el) => el.contains(line) && el.contains(nameField()))).toBe(true);
    const call =
      scrolled.mock.calls[scrolled.mock.contexts.findIndex((el) => (el as Element).contains(line))];
    expect(call[0]).toMatchObject({ block: "nearest" });
  });

  it("focus_moves_to_the_invalid_field: a refused create focuses the name", async () => {
    const backend = await setup();
    await versionsLoaded();
    fireEvent.change(nameField(), { target: { value: "   " } });
    createButton().focus();
    fireEvent.click(createButton());
    await act(async () => {});
    expect(document.activeElement).toBe(nameField());
    expect(within(dialog()).getByText("Enter a name.")).toBeTruthy();
    expect(backend.count("instance_create")).toBe(0);
  });

  it("offline with a cached list shows the offline caption, with another refresh failure the not-current caption", async () => {
    await setup();
    await versionsLoaded();
    act(() => useApp.setState({ versionsStale: "offline" }));
    expect(within(dialog()).getByText("Offline: saved list")).toBeTruthy();
    act(() => useApp.setState({ versionsStale: "other" }));
    expect(within(dialog()).getByText("Saved list, not current")).toBeTruthy();
    expect(createButton().getAttribute("aria-disabled")).toBeNull();
  });

  it("offline without a cached list shows the connection error with Try again and a disabled create button described by it", async () => {
    const backend = await setup(undefined, (b) => (b.versionsFails = err("offline")));
    const text = await within(dialog()).findByText(
      "No connection. The version list needs the internet the first time.",
    );
    const button = createButton();
    expect(button.getAttribute("aria-disabled")).toBe("true");
    expect(button.getAttribute("aria-describedby")).toBe(text.id);
    backend.versionsFails = null;
    fireEvent.click(within(dialog()).getByRole("button", { name: "Try again" }));
    await versionsLoaded();
    expect(createButton().getAttribute("aria-disabled")).toBeNull();
  });

  it("another version list failure shows its own inline error", async () => {
    await setup(undefined, (b) => (b.versionsFails = err("serverError")));
    expect(await within(dialog()).findByText("The version list could not be loaded.")).toBeTruthy();
  });

  it("loader versions offline show their own text with Try again", async () => {
    let fail = true;
    const backend = await setup(undefined, (b) => {
      const ok = b.loaderVersions;
      b.loaderVersions = (k, g) => {
        if (fail) throw err("network");
        return ok(k, g);
      };
    });
    await versionsLoaded();
    await chooseLoader("Quilt");
    const text = await within(dialog()).findByText(
      "No connection. Loader versions cannot be loaded right now.",
    );
    expect(createButton().getAttribute("aria-describedby")).toBe(text.id);
    fail = false;
    fireEvent.click(within(dialog()).getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(loaderVersionTrigger().textContent).toContain("0.17.3"));
    expect(backend.count("loader_versions")).toBe(2);
  });

  it("the created row is selected, scrolled into view and focused", async () => {
    await setup();
    await versionsLoaded();
    await chooseVersion("1.20.1");
    await chooseLoader("Forge");
    // Vanilla: the dialog closes right after creating (profiles are tested below).
    fireEvent.click(within(dialog()).getByRole("radio", { name: "Vanilla" }));
    fireEvent.click(createButton());
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(toast).toHaveBeenCalledWith("⁨1.20.1 Forge⁩ created");
    const row = await waitFor(() => {
      const el = document.querySelector<HTMLElement>('[data-instance-row="1.20.1-forge"]');
      expect(el).not.toBeNull();
      return el!;
    });
    await waitFor(() => expect(document.activeElement).toBe(row));
    expect(row.getAttribute("aria-current")).toBe("true");
    expect(row.scrollIntoView).toHaveBeenCalled();
  });

  it("the created toast isolates a name with bidi controls", async () => {
    await setup();
    await versionsLoaded();
    fireEvent.change(nameField(), { target: { value: "Al‮pha" } });
    fireEvent.click(createButton());
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(toast).toHaveBeenCalledWith("⁨Alpha⁩ created");
  });

  it("from the empty state the first instance takes the focus of the unmounted button", async () => {
    await setup([]);
    await versionsLoaded();
    fireEvent.click(createButton());
    await waitFor(() =>
      expect(document.activeElement).toBe(document.querySelector('[data-instance-row="1.21.11"]')),
    );
  });

  it("search matches case-insensitively, and an empty result offers to reset the filters where that helps", async () => {
    await setup();
    await versionsLoaded();
    fireEvent.click(versionTrigger());
    const input = await screen.findByPlaceholderText("Search");
    fireEvent.change(input, { target: { value: "PRE" } });
    // Releases only: no match, and the default filter would not show one either.
    expect(await screen.findByText("No version matches “PRE”")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Reset filters" })).toBeNull();
    fireEvent.keyDown(input, { key: "Escape" });
    await waitFor(() => expect(screen.queryByPlaceholderText("Search")).toBeNull());
    fireEvent.click(within(dialog()).getByRole("checkbox", { name: "Snapshots" }));
    await chooseVersion("1.14 Pre-Release 1", "pre");
    // All filters off hides everything; resetting brings the releases back.
    for (const name of ["Releases", "Snapshots"]) {
      fireEvent.click(within(dialog()).getByRole("checkbox", { name }));
    }
    fireEvent.click(versionTrigger());
    expect(await screen.findByText("The filters hide every version")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Reset filters" }));
    expect(await screen.findByRole("option", { name: "1.21.11" })).toBeTruthy();
  });

  it("without any loader from the backend only 'No loader' is offered", async () => {
    await setup(undefined, (b) => (b.loaders = []));
    await versionsLoaded();
    expect(
      within(within(dialog()).getByRole("radiogroup", { name: "Loader" }))
        .getAllByRole("radio")
        .map((r) => r.textContent),
    ).toEqual(["No loader"]);
  });

  it("stable loader builds get no badge, only the recommended one is marked (the mapping itself is tested in Rust)", async () => {
    await setup(undefined, (b) => {
      // Stable data only: this checks the rendering, not the Fabric mapping.
      b.loaderVersions = () => ({
        versions: [
          { id: "0.20.1", stable: true },
          { id: "0.20.0", stable: true },
          { id: "0.19.5", stable: true },
        ],
        recommended: "0.20.1",
      });
    });
    await versionsLoaded();
    await chooseLoader("Fabric");
    await waitFor(() => expect(loaderVersionTrigger().textContent).toContain("0.20.1"));
    fireEvent.click(loaderVersionTrigger());
    const options = await screen.findAllByRole("option");
    expect(options.map((o) => o.textContent)).toEqual(["0.20.1Recommended", "0.20.0", "0.19.5"]);
    expect(screen.queryByText("Unstable")).toBeNull();
  });

  it("name check equals the backend: a tab is refused inline, a trailing space is not counted", async () => {
    const backend = await setup();
    await versionsLoaded();
    fireEvent.change(nameField(), { target: { value: "Mira	world" } });
    fireEvent.blur(nameField());
    expect(within(dialog()).getByText("No control characters such as tabs.")).toBeTruthy();
    fireEvent.click(createButton());
    await act(async () => {});
    expect(backend.count("instance_create")).toBe(0);
    // 64 characters plus a trailing space: valid, and the counter shows what is checked.
    fireEvent.change(nameField(), { target: { value: `${"x".repeat(64)} ` } });
    expect(within(dialog()).getByText("64/64")).toBeTruthy();
    expect(within(dialog()).queryByText("At most 64 characters.")).toBeNull();
    // A leading U+FEFF is kept by the backend's trim, so 64 more characters are one too many.
    fireEvent.change(nameField(), { target: { value: `﻿${"x".repeat(64)}` } });
    expect(within(dialog()).getByText("At most 64 characters.")).toBeTruthy();
    expect(within(dialog()).getByText("65/64")).toBeTruthy();
    fireEvent.change(nameField(), { target: { value: " Kept " } });
    fireEvent.click(createButton());
    await waitFor(() => expect(backend.count("instance_create")).toBe(1));
    expect((backend.of("instance_create")[0].req as { name: string }).name).toBe("Kept");
  });

  it("a failing loader list says so with Try again instead of offering only No loader silently", async () => {
    const backend = await setup(undefined, (b) => (b.loaderKindsFails = err("internal")));
    await versionsLoaded();
    expect(await within(dialog()).findByText("The loader list could not be loaded.")).toBeTruthy();
    backend.loaderKindsFails = null;
    fireEvent.click(within(dialog()).getByRole("button", { name: "Try again" }));
    expect(await within(dialog()).findByRole("radio", { name: "Fabric" })).toBeTruthy();
    expect(within(dialog()).queryByText("The loader list could not be loaded.")).toBeNull();
  });

  it("while the version list loads the trigger holds the first focus, cannot open and says why", async () => {
    const gate = deferred();
    await setup(undefined, (b) => (b.versionsGate = gate.promise));
    const trigger = versionTrigger();
    await waitFor(() => expect(document.activeElement).toBe(trigger));
    expect(trigger.textContent).toBe("Loading versions…");
    expect(trigger.getAttribute("aria-disabled")).toBe("true");
    expect(createButton().getAttribute("aria-describedby")).toBe(trigger.id);
    fireEvent.click(trigger);
    await act(async () => {});
    expect(screen.queryByPlaceholderText("Search")).toBeNull();
    gate.resolve();
    await versionsLoaded();
    expect(document.activeElement).toBe(versionTrigger());
    expect(versionTrigger().getAttribute("aria-disabled")).toBeNull();
  });

  it("under StrictMode (as main.tsx renders) the loader list still arrives", async () => {
    instancesBackend([instance("x", { name: "Existing" })]);
    render(
      <StrictMode>
        <TooltipProvider delay={0}>
          <InstancesView />
        </TooltipProvider>
      </StrictMode>,
    );
    await waitFor(() => expect(useApp.getState().instances.status).toBe("ready"));
    await openDialog();
    expect(await within(dialog()).findByRole("radio", { name: "Fabric" })).toBeTruthy();
  });
});

describe("performance profile", () => {
  const profileGroup = () =>
    within(dialog()).getByRole("radiogroup", { name: "Performance profile" });
  const profile = (name: string) => within(profileGroup()).getByRole("radio", { name });
  const checked = (name: string) => profile(name).getAttribute("aria-checked");
  const described = (el: HTMLElement) =>
    (el.getAttribute("aria-describedby") ?? "")
      .split(" ")
      .map((id) => document.getElementById(id)?.textContent ?? "")
      .join(" ");
  const primary = createButton;
  const plain = (s: string) => s.replace(/[⁦-⁩]/g, "");

  it("without a loader only Vanilla can be chosen, and the group says why", async () => {
    await setup();
    await versionsLoaded();
    expect(checked("Vanilla")).toBe("true");
    for (const name of ["Max FPS", "Balanced"]) {
      expect(profile(name).hasAttribute("data-disabled")).toBe(true);
    }
    expect(described(profileGroup())).toContain("Performance mods need a loader.");
  });

  it("a loader preselects Max FPS, and each choice explains itself", async () => {
    await setup();
    await versionsLoaded();
    await chooseLoader("Fabric");
    await waitFor(() => expect(checked("Max FPS")).toBe("true"));
    expect(described(profileGroup())).toContain("Installs mods that raise the frame rate.");
    fireEvent.click(profile("Balanced"));
    await waitFor(() => expect(checked("Balanced")).toBe("true"));
    expect(described(profileGroup())).toContain("Installs a few mods");
    // Back to no loader: Vanilla again, the choice is not kept for a loader-less instance.
    await chooseLoader("No loader");
    await waitFor(() => expect(checked("Vanilla")).toBe("true"));
  });

  it("Vanilla with a loader creates and closes without a profile", async () => {
    const backend = await setup();
    await versionsLoaded();
    await chooseLoader("Fabric");
    await waitFor(() => expect(loaderVersionTrigger().textContent).toContain("0.17.3"));
    fireEvent.click(profile("Vanilla"));
    fireEvent.click(primary());
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(backend.count("profile_plan")).toBe(0);
  });

  it("after creating, the plan and its notes show before anything installs; one click installs once", async () => {
    const backend = await setup(undefined, (b) => {
      const base = b.profilePlan;
      b.profilePlan = (i, p) => ({
        ...base(i, p),
        skipped: [{ slot: "s", title: "Starlight", reason: { kind: "notAvailable" } }],
        prereleases: [
          { slot: "m", title: "More Culling", version: "1.0-beta", versionType: "beta" },
        ],
      });
    });
    await versionsLoaded();
    await chooseLoader("Fabric");
    await waitFor(() => expect(loaderVersionTrigger().textContent).toContain("0.17.3"));
    fireEvent.click(primary());
    expect(
      await within(dialog()).findByRole("heading", {
        name: (n) => plain(n) === "Performance profile for 1.21.11 Fabric",
      }),
    ).toBeTruthy();
    expect(await within(dialog()).findByText("Sodium")).toBeTruthy();
    const text = plain(dialog().textContent ?? "");
    expect(text).toContain("Not available for 1.21.11: Starlight");
    expect(text).toContain("Pre-release versions used: More Culling 1.0-beta");
    expect(backend.of("profile_plan")).toEqual([{ instance: "1.21.11-fabric", profile: "maxFps" }]);
    expect(backend.count("content_install")).toBe(0);
    // The instance exists already.
    expect(backend.list.map((i) => i.id)).toContain("1.21.11-fabric");

    fireEvent.click(primary());
    fireEvent.click(primary());
    await waitFor(() => expect(backend.count("content_install")).toBe(1));
    expect(primary().textContent).toBe("Installing…");
    expect(
      within(dialog()).getByRole("button", { name: "Close" }).getAttribute("aria-disabled"),
    ).toBe("true");
    act(() => backend.installs[0].onmessage?.({ event: "started", data: { op: 1 } }));
    act(() => backend.installs[0].onmessage?.({ event: "installed", data: { files: [] } }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(backend.of("profile_record")).toEqual([{ profilePlanId: "pp-maxFps" }]);
    expect(toast).toHaveBeenCalledWith(
      "⁨1.21.11 Fabric⁩ created. Some profile mods were left out; see Content.",
    );
    const row = await waitFor(() => {
      const el = document.querySelector<HTMLElement>('[data-instance-row="1.21.11-fabric"]');
      expect(el).not.toBeNull();
      return el!;
    });
    await waitFor(() => expect(document.activeElement).toBe(row));
  });

  it("while the plan loads, Install profile is inert and names the line that says why", async () => {
    const gate = deferred();
    await setup(undefined, (b) => {
      b.planGate = gate.promise;
    });
    await versionsLoaded();
    await chooseLoader("Fabric");
    await waitFor(() => expect(loaderVersionTrigger().textContent).toContain("0.17.3"));
    fireEvent.click(primary());
    const line = await within(dialog()).findByText("Finding the mods for this game version…");
    await waitFor(() => expect(primary().textContent).toBe("Install profile"));
    expect(primary().getAttribute("aria-disabled")).toBe("true");
    expect(line.id).not.toBe("");
    expect(primary().getAttribute("aria-describedby")).toBe(line.id);
    await act(async () => gate.resolve());
    await within(dialog()).findByText("Sodium");
    expect(primary().getAttribute("aria-describedby")).toBeNull();
  });

  it("a failed profile keeps the instance and offers Try again and Close", async () => {
    const backend = await setup();
    await versionsLoaded();
    await chooseLoader("Fabric");
    await waitFor(() => expect(loaderVersionTrigger().textContent).toContain("0.17.3"));
    fireEvent.click(primary());
    await within(dialog()).findByText("Sodium");
    fireEvent.click(primary());
    await waitFor(() => expect(backend.count("content_install")).toBe(1));
    act(() =>
      backend.installs[0].onmessage?.({ event: "failed", data: { error: err("offline") } }),
    );
    expect(
      await within(dialog()).findByText("Instance created, profile not installed."),
    ).toBeTruthy();
    expect(backend.count("profile_record")).toBe(0);
    await waitFor(() =>
      expect(useApp.getState().instances.data?.map((i) => i.id)).toContain("1.21.11-fabric"),
    );
    // Try again resolves anew (a plan works once) and installs again.
    fireEvent.click(within(dialog()).getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(backend.count("profile_plan")).toBe(2));
    await waitFor(() => expect(primary().textContent).toBe("Install profile"));
    fireEvent.click(within(dialog()).getAllByRole("button", { name: "Close" }).at(-1)!);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(toast).toHaveBeenCalledWith("⁨1.21.11 Fabric⁩ created");
  });

  it("a refused plan says so with Try again; the instance stays", async () => {
    let fail = true;
    const backend = await setup(undefined, (b) => {
      const base = b.profilePlan;
      b.profilePlan = (i, p) => {
        if (fail) throw err("offline");
        return base(i, p);
      };
    });
    await versionsLoaded();
    await chooseLoader("Fabric");
    await waitFor(() => expect(loaderVersionTrigger().textContent).toContain("0.17.3"));
    fireEvent.click(primary());
    expect(
      await within(dialog()).findByText("Instance created, profile not installed."),
    ).toBeTruthy();
    expect(primary().getAttribute("aria-disabled")).toBe("true");
    fail = false;
    fireEvent.click(within(dialog()).getByRole("button", { name: "Try again" }));
    expect(await within(dialog()).findByText("Sodium")).toBeTruthy();
    expect(backend.count("profile_plan")).toBe(2);
  });

  it("German texts", async () => {
    initI18n("de", "de-AT");
    await setup();
    expect(
      await within(dialog()).findByRole("radiogroup", { name: "Leistungsprofil" }),
    ).toBeTruthy();
    expect(within(dialog()).getByRole("radio", { name: "Ausgewogen" })).toBeTruthy();
    expect(dialog().textContent).toContain("Leistungs-Mods brauchen einen Loader.");
  });
});

describe("Hengst mod", () => {
  const PAIRS = {
    version: "0.1.0",
    pairs: [
      { game: "1.8.9", loader: "legacy-fabric" as const },
      { game: "1.21.11", loader: "fabric" as const },
    ],
  };
  const withMod = (b: ReturnType<typeof instancesBackend>) => {
    b.companionOffer = PAIRS;
  };
  const modSwitch = () =>
    within(dialog()).getByRole("switch", { name: "Install the Hengst mod" }) as HTMLElement;
  const described = (el: HTMLElement) =>
    (el.getAttribute("aria-describedby") ?? "")
      .split(" ")
      .map((id) => document.getElementById(id)?.textContent ?? "")
      .join(" ");
  const primary = createButton;
  const plain = (s: string) => s.replace(/[⁦-⁩]/g, "");
  const profileRadio = (name: string) =>
    within(within(dialog()).getByRole("radiogroup", { name: "Performance profile" })).getByRole(
      "radio",
      { name },
    );
  const finish = (backend: ReturnType<typeof instancesBackend>, i: number) =>
    act(() => {
      backend.installs[i].onmessage?.({ event: "started", data: { op: i + 1 } });
      backend.installs[i].onmessage?.({ event: "installed", data: { files: [] } });
    });

  it("a build without the mod shows no field", async () => {
    await setup();
    await versionsLoaded();
    await chooseLoader("Fabric");
    expect(within(dialog()).queryByRole("switch", { name: "Install the Hengst mod" })).toBeNull();
    expect(dialog().textContent).not.toContain("Hengst");
  });

  it("is on for a supported pair; elsewhere off and disabled, with the reason", async () => {
    await setup(undefined, withMod);
    await versionsLoaded();
    // No loader: needs Fabric or Legacy Fabric.
    await waitFor(() => expect(modSwitch().getAttribute("aria-checked")).toBe("false"));
    expect(modSwitch().hasAttribute("data-disabled")).toBe(true);
    expect(described(modSwitch())).toContain("Needs Fabric or Legacy Fabric.");
    await chooseLoader("Quilt");
    expect(described(modSwitch())).toContain("Needs Fabric or Legacy Fabric.");
    // Fabric on 1.21.11: preselected, with the help line.
    await chooseLoader("Fabric");
    await waitFor(() => expect(modSwitch().getAttribute("aria-checked")).toBe("true"));
    expect(modSwitch().hasAttribute("data-disabled")).toBe(false);
    expect(described(modSwitch())).toContain("HUD and comfort features in the game.");
    // Fabric on another version: the versions it exists for.
    await chooseVersion("1.20.1");
    await waitFor(() => expect(modSwitch().getAttribute("aria-checked")).toBe("false"));
    expect(modSwitch().hasAttribute("data-disabled")).toBe(true);
    expect(plain(described(modSwitch()))).toContain(
      "The Hengst mod is available for 1.8.9 (Legacy Fabric) and 1.21.11 (Fabric).",
    );
  });

  it("turned off, Vanilla creates and closes without the mod", async () => {
    const backend = await setup(undefined, withMod);
    await versionsLoaded();
    await chooseLoader("Fabric");
    await waitFor(() => expect(modSwitch().getAttribute("aria-checked")).toBe("true"));
    fireEvent.click(modSwitch());
    await waitFor(() => expect(modSwitch().getAttribute("aria-checked")).toBe("false"));
    fireEvent.click(profileRadio("Vanilla"));
    await waitFor(() => expect(loaderVersionTrigger().textContent).toContain("0.17.3"));
    fireEvent.click(primary());
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(backend.count("companion_plan")).toBe(0);
  });

  it("profile and Hengst mod install in one progress, the mod planned after the profile", async () => {
    const backend = await setup(undefined, withMod);
    await versionsLoaded();
    await chooseLoader("Fabric");
    await waitFor(() => expect(loaderVersionTrigger().textContent).toContain("0.17.3"));
    fireEvent.click(primary());
    await within(dialog()).findByText("Sodium");
    expect(dialog().textContent).toContain("The Hengst mod is installed after it.");
    await waitFor(() => expect(primary().textContent).toBe("Install profile and Hengst mod"));
    expect(backend.count("companion_plan")).toBe(0);
    fireEvent.click(primary());
    fireEvent.click(primary());
    await waitFor(() => expect(backend.count("content_install")).toBe(1));
    finish(backend, 0);
    // The profile is in: recorded, then the mod is planned and installed plan by plan.
    await waitFor(() => expect(backend.count("profile_record")).toBe(1));
    await waitFor(() => expect(backend.count("content_install")).toBe(2));
    expect(backend.of("companion_plan")).toEqual([{ instance: "1.21.11-fabric" }]);
    expect(primary().textContent).toBe("Installing…");
    finish(backend, 1);
    await waitFor(() => expect(backend.count("content_install")).toBe(3));
    finish(backend, 2);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(backend.of("content_install").map((a) => a.planId)).toEqual([
      "plan-maxFps",
      "plan-modrinth",
      "plan-companion",
    ]);
    expect(toast).toHaveBeenCalledWith("⁨1.21.11 Fabric⁩ created");
  });

  it("with Vanilla the step shows the mod's plan", async () => {
    const backend = await setup(undefined, withMod);
    await versionsLoaded();
    await chooseLoader("Fabric");
    fireEvent.click(profileRadio("Vanilla"));
    await waitFor(() => expect(loaderVersionTrigger().textContent).toContain("0.17.3"));
    fireEvent.click(primary());
    expect(
      await within(dialog()).findByRole("heading", {
        name: (n) => plain(n) === "Hengst mod for 1.21.11 Fabric",
      }),
    ).toBeTruthy();
    expect(await within(dialog()).findByText("Hengst")).toBeTruthy();
    expect(within(dialog()).getByText("Fabric API")).toBeTruthy();
    expect(primary().textContent).toBe("Install Hengst mod");
    expect(backend.count("profile_plan")).toBe(0);
    fireEvent.click(primary());
    await waitFor(() => expect(backend.count("content_install")).toBe(1));
    finish(backend, 0);
    await waitFor(() => expect(backend.count("content_install")).toBe(2));
    finish(backend, 1);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(backend.count("profile_record")).toBe(0);
    expect(backend.count("companion_plan")).toBe(1);
  });

  it("a failed Hengst mod keeps the instance; Try again plans only the mod again", async () => {
    const backend = await setup(undefined, withMod);
    await versionsLoaded();
    await chooseLoader("Fabric");
    await waitFor(() => expect(loaderVersionTrigger().textContent).toContain("0.17.3"));
    fireEvent.click(primary());
    await within(dialog()).findByText("Sodium");
    fireEvent.click(primary());
    await waitFor(() => expect(backend.count("content_install")).toBe(1));
    finish(backend, 0);
    await waitFor(() => expect(backend.count("content_install")).toBe(2));
    act(() =>
      backend.installs[1].onmessage?.({ event: "failed", data: { error: err("offline") } }),
    );
    expect(
      await within(dialog()).findByText("Instance created, Hengst mod not installed."),
    ).toBeTruthy();
    expect(backend.list.map((i) => i.id)).toContain("1.21.11-fabric");
    fireEvent.click(within(dialog()).getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(backend.count("companion_plan")).toBe(2));
    expect(backend.count("profile_plan")).toBe(1);
    await waitFor(() => expect(primary().textContent).toBe("Install Hengst mod"));
    expect(primary().getAttribute("aria-disabled")).toBeNull();
  });

  it("German texts", async () => {
    initI18n("de", "de-AT");
    await setup(undefined, withMod);
    expect(
      await within(dialog()).findByRole("switch", { name: "Hengst-Mod installieren" }),
    ).toBeTruthy();
    expect(dialog().textContent).toContain("Braucht Fabric oder Legacy Fabric.");
  });
});
