import { clearMocks } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { VirtuosoMockContext } from "react-virtuoso";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { initI18n } from "@/i18n";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import { useApp } from "@/stores/app";
import { contentBackend, deferred, err, fabric } from "@/test/contentBackend";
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

const plain = (s: string | null) => (s ?? "").replace(/[⁦-⁩]/g, "");
const applyButton = () => screen.findByRole("button", { name: "Apply profile…" });
const dialog = () => screen.getByRole("dialog");
const primary = () =>
  within(dialog())
    .getAllByRole("button")
    .find((b) => b.getAttribute("data-variant") === "primary")!;

describe("profile line in Content", () => {
  it("names the applied profile and the slots it left out", async () => {
    show(undefined, (b) => {
      b.profiles = () => ({
        range: "1.21.x",
        available: ["vanilla", "balanced", "maxFps"],
        current: {
          id: "maxFps",
          revision: "r1",
          appliedAt: 1,
          skipped: [
            { slot: "a", title: "Starlight", reason: { kind: "notAvailable" } },
            { slot: "b", title: "Phosphor", reason: { kind: "conflict", with: "Sodium" } },
          ],
        },
      });
    });
    expect(await screen.findByText("Profile: Max FPS")).toBeTruthy();
    const notes = document.querySelector('[data-slot="profile-notes"]');
    expect(plain(notes?.textContent ?? "")).toBe(
      "Not available for 1.21.11: StarlightLeft out because of Sodium: Phosphor",
    );
    expect(await applyButton()).toBeTruthy();
  });

  it("without a profile range there is no profile line", async () => {
    const b = show(undefined, (b) => {
      b.profiles = () => ({ range: null, available: ["vanilla"], current: null });
    });
    await waitFor(() => expect(b.count("profiles_for")).toBe(1));
    await act(async () => {});
    expect(screen.queryByRole("button", { name: "Apply profile…" })).toBeNull();
    expect(screen.queryByText(/^Profile:/)).toBeNull();
  });

  it("while the profile is read, nothing holds space that could collapse", async () => {
    const gate = deferred();
    const b = show(undefined, (b) => {
      b.profilesGate = gate.promise;
      b.profiles = () => ({ range: null, available: ["vanilla"], current: null });
    });
    expect(await screen.findByRole("heading", { name: "No mods yet" })).toBeTruthy();
    await waitFor(() => expect(b.count("profiles_for")).toBe(1));
    // Past the 200 ms after which a skeleton would show.
    await act(() => new Promise((r) => setTimeout(r, 250)));
    expect(document.querySelector('[aria-busy="true"]')).toBeNull();
    expect(document.querySelector('[data-slot="skeleton"]')).toBeNull();
    await act(async () => gate.resolve());
    expect(screen.queryByText(/^Profile:/)).toBeNull();
  });

  it("a covered instance shows its line once the profile is read", async () => {
    const gate = deferred();
    show(undefined, (b) => {
      b.profilesGate = gate.promise;
    });
    expect(await screen.findByRole("heading", { name: "No mods yet" })).toBeTruthy();
    expect(screen.queryByText("Profile: none")).toBeNull();
    await act(async () => gate.resolve());
    expect(await screen.findByText("Profile: none")).toBeTruthy();
  });

  it("a failed read says so with Try again", async () => {
    let fail = true;
    show(undefined, (b) => {
      const base = b.profiles;
      b.profiles = (i) => {
        if (fail) throw err("internal");
        return base(i);
      };
    });
    expect(await screen.findByText("The profile could not be read.")).toBeTruthy();
    fail = false;
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(await screen.findByText("Profile: none")).toBeTruthy();
  });

  it("is inert while the instance's game runs, and says why", async () => {
    useApp.setState({ activeInstance: "mods" });
    show();
    const button = await applyButton();
    expect(button.getAttribute("aria-disabled")).toBe("true");
    expect(button.getAttribute("aria-describedby")).toBe("content-lock-reason");
    fireEvent.click(button);
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("Apply profile", () => {
  it("plans the chosen profile, shows its notes, installs once and records it", async () => {
    const b = show(undefined, (b) => {
      const base = b.profilePlan;
      b.profilePlan = (i, p) => ({
        ...base(i, p),
        skipped: [{ slot: "s", title: "Starlight", reason: { kind: "notAvailable" } }],
      });
    });
    fireEvent.click(await applyButton());
    expect(
      await screen.findByRole("heading", {
        name: (n) => plain(n) === "Apply a profile to mods",
      }),
    ).toBeTruthy();
    // Max FPS first when nothing is applied.
    const group = within(dialog()).getByRole("radiogroup", { name: "Performance profile" });
    expect(within(group).getByRole("radio", { name: "Max FPS" }).getAttribute("aria-checked")).toBe(
      "true",
    );
    await waitFor(() =>
      expect(b.of("profile_plan")).toEqual([{ instance: "mods", profile: "maxFps" }]),
    );
    fireEvent.click(within(group).getByRole("radio", { name: "Balanced" }));
    await waitFor(() => expect(b.count("profile_plan")).toBe(2));
    expect(b.of("profile_plan")[1]).toEqual({ instance: "mods", profile: "balanced" });
    expect(await within(dialog()).findByText("Sodium")).toBeTruthy();
    expect(plain(dialog().textContent)).toContain("Not available for 1.21.11: Starlight");
    expect(b.count("content_install")).toBe(0);

    fireEvent.click(primary());
    fireEvent.click(primary());
    await waitFor(() => expect(b.count("content_install")).toBe(1));
    expect(b.of("content_install")[0].planId).toBe("plan-balanced");
    act(() => b.install().onmessage?.({ event: "installed", data: { files: [] } }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(b.of("profile_record")).toEqual([{ profilePlanId: "pp-balanced" }]);
    expect(toast).toHaveBeenCalledWith("Balanced applied to ⁨mods⁩");
    // The line reads the profile again.
    await waitFor(() => expect(b.count("profiles_for")).toBe(2));
    await waitFor(() => expect(document.activeElement?.textContent).toBe("Apply profile…"));
  });

  it("nothing to add: says so and only applies", async () => {
    const b = show(undefined, (b) => {
      const base = b.profilePlan;
      b.profilePlan = (i, p) => ({ ...base(i, p), plans: [] });
    });
    fireEvent.click(await applyButton());
    expect(
      await within(dialog()).findByText(
        "Nothing to install. Mods of an earlier profile stay; remove them under Installed if you do not want them.",
      ),
    ).toBeTruthy();
    expect(primary().textContent).toBe("Apply");
    fireEvent.click(primary());
    await waitFor(() => expect(b.count("profile_record")).toBe(1));
    expect(b.count("content_install")).toBe(0);
  });

  it("while the plan loads, Install profile is inert and names the line that says why", async () => {
    const gate = deferred();
    show(undefined, (b) => {
      b.planGate = gate.promise;
    });
    fireEvent.click(await applyButton());
    const line = await within(dialog()).findByText("Finding the mods for this game version…");
    expect(primary().getAttribute("aria-disabled")).toBe("true");
    expect(line.id).not.toBe("");
    expect(primary().getAttribute("aria-describedby")).toBe(line.id);
    await act(async () => gate.resolve());
    await within(dialog()).findByText("Sodium");
    expect(primary().getAttribute("aria-describedby")).toBeNull();
  });

  it("a failed install says so and plans again", async () => {
    const b = show();
    fireEvent.click(await applyButton());
    await within(dialog()).findByText("Sodium");
    fireEvent.click(primary());
    await waitFor(() => expect(b.count("content_install")).toBe(1));
    act(() => b.install().onmessage?.({ event: "failed", data: { error: err("offline") } }));
    expect(await within(dialog()).findByText("The profile was not installed.")).toBeTruthy();
    await waitFor(() => expect(b.count("profile_plan")).toBe(2));
    expect(b.count("profile_record")).toBe(0);
  });

  it("German texts", async () => {
    initI18n("de", "de-AT");
    show([fabric("mods", { selected: true })]);
    fireEvent.click(await screen.findByRole("button", { name: "Profil anwenden…" }));
    expect(await screen.findByRole("radiogroup", { name: "Leistungsprofil" })).toBeTruthy();
    expect(screen.getByText("Profil: keines")).toBeTruthy();
  });
});
