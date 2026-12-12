import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { initI18n, setLanguage } from "@/i18n";
import type { SettingsDto } from "@/ipc/bindings/SettingsDto";
import { useApp } from "@/stores/app";
import { SettingsView } from "./SettingsView";

/** The language list the view offers: the real one, or a test list (no extra language file). */
const fake = vi.hoisted(() => ({ choices: null as null | { code: string; name: string }[] }));
vi.mock("@/i18n", async (importOriginal) => {
  const real = await importOriginal<typeof import("@/i18n")>();
  return { ...real, languageChoices: () => fake.choices ?? real.languageChoices() };
});

initI18n("en", "en-US");

const FOUR = [
  { code: "de", name: "Deutsch" },
  { code: "en", name: "English" },
  { code: "fr", name: "Français" },
  { code: "nl", name: "Nederlands" },
];
const FIVE = [...FOUR.slice(0, 3), { code: "it", name: "Italiano" }, FOUR[3]];

const initial = useApp.getState();
const saved: SettingsDto = {
  language: null,
  theme: "system",
  memoryMb: 2048,
  javaOverride: null,
  minimizeOnLaunch: true,
  selectedInstance: null,
  devAccount: false,
  notice: null,
  memoryAuto: true,
  gc: "auto",
  priority: "normal",
  gpuHighPerformance: false,
};

let patches: { language?: unknown }[] = [];
let fail = false;

function show(language: string | null = null) {
  useApp.setState({ settings: { status: "ready", data: { ...saved, language } } });
  return render(
    <TooltipProvider>
      <SettingsView />
    </TooltipProvider>,
  );
}

beforeEach(() => {
  fake.choices = null;
  fail = false;
  patches = [];
  setLanguage("en");
  useApp.setState({ ...initial, settings: { status: "ready", data: saved } }, true);
  mockIPC(async (cmd, args) => {
    if (cmd === "app_info")
      return {
        version: "0.1.0",
        dataDir: "C:\\data\\HengstClient",
        devBuild: false,
        devOffline: false,
        installedMemoryMb: 16384,
      };
    if (cmd === "game_versions")
      return { versions: [], latestRelease: "", latestSnapshot: "", fromCache: true };
    if (cmd === "gpu_status") return { enabled: false, ours: 0, foreign: 0 };
    if (cmd === "settings_update") {
      const patch = (args as { patch: { language: { op: string; value?: string } } }).patch;
      patches.push(patch);
      if (fail) throw { code: "internal", params: {}, action: null, detail: "disk full" };
      return { ...saved, language: patch.language.value ?? null };
    }
    return undefined;
  });
});
afterEach(() => {
  cleanup();
  clearMocks();
});

const group = (title = "Language") => screen.getByRole("radiogroup", { name: title });
const names = (els: HTMLElement[]) => els.map((e) => e.textContent);

/** A Base UI select item reacts to the pointer sequence, not to a bare click. */
function pick(option: HTMLElement) {
  fireEvent.pointerDown(option);
  fireEvent.mouseDown(option);
  fireEvent.pointerUp(option);
  fireEvent.mouseUp(option);
  fireEvent.click(option);
}

describe("language choice", () => {
  it("offers System, then every language by its own name, sorted by that name", () => {
    show();
    expect(names(within(group()).getAllByRole("radio"))).toEqual(["System", "Deutsch", "English"]);
    expect(
      within(group()).getByRole("radio", { name: "System" }).getAttribute("aria-checked"),
    ).toBe("true");
  });

  it("shows each language in its own name whatever the UI language is", () => {
    setLanguage("de");
    show("de");
    const languages = group("Sprache");
    expect(names(within(languages).getAllByRole("radio"))).toEqual([
      "System",
      "Deutsch",
      "English",
    ]);
    expect(
      within(languages).getByRole("radio", { name: "Deutsch" }).getAttribute("aria-checked"),
    ).toBe("true");
  });

  it("saves the code of the chosen language", async () => {
    show("de");
    fireEvent.click(screen.getByRole("radio", { name: "English" }));
    await waitFor(() => expect(patches).toHaveLength(1));
    expect(patches[0].language).toEqual({ op: "set", value: "en" });
    await waitFor(() => expect(useApp.getState().settings.data?.language).toBe("en"));
  });

  it("a saved language this version has no file for shows as System", () => {
    show("pt-BR");
    expect(
      within(group()).getByRole("radio", { name: "System" }).getAttribute("aria-checked"),
    ).toBe("true");
    expect(group().querySelectorAll("[aria-checked=true]")).toHaveLength(1);
  });

  it("up to four languages stay segments", () => {
    fake.choices = FOUR;
    show("fr");
    expect(names(within(group()).getAllByRole("radio"))).toEqual([
      "System",
      "Deutsch",
      "English",
      "Français",
      "Nederlands",
    ]);
    expect(screen.getByRole("radio", { name: "Français" }).getAttribute("aria-checked")).toBe(
      "true",
    );
    expect(screen.queryByRole("combobox")).toBeNull();
  });

  it("five languages and more are a select of width 240 under the same label", async () => {
    fake.choices = FIVE;
    show("fr");
    const trigger = await screen.findByRole("combobox", { name: /^Language/ });
    expect(screen.queryByRole("radiogroup", { name: "Language" })).toBeNull();
    expect(trigger.className).toContain("w-60");
    expect(trigger.textContent).toBe("Français");
    fireEvent.click(trigger);
    const options = await screen.findAllByRole("option");
    expect(names(options)).toEqual([
      "System",
      "Deutsch",
      "English",
      "Français",
      "Italiano",
      "Nederlands",
    ]);
    pick(screen.getByRole("option", { name: "Italiano" }));
    await waitFor(() => expect(patches).toHaveLength(1));
    expect(patches[0].language).toEqual({ op: "set", value: "it" });
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: /^Language/ }).textContent).toBe("Italiano"),
    );
  });

  it("System in the select clears the setting", async () => {
    fake.choices = FIVE;
    show("it");
    fireEvent.click(await screen.findByRole("combobox", { name: /^Language/ }));
    pick(await screen.findByRole("option", { name: "System" }));
    await waitFor(() => expect(patches).toHaveLength(1));
    expect(patches[0].language).toEqual({ op: "clear" });
  });

  it("a failed save in the select returns to the saved language and says so", async () => {
    fake.choices = FIVE;
    fail = true;
    show("fr");
    fireEvent.click(await screen.findByRole("combobox", { name: /^Language/ }));
    pick(await screen.findByRole("option", { name: "Nederlands" }));
    expect(await screen.findByText("The setting could not be saved.")).toBeTruthy();
    expect(screen.getByRole("combobox", { name: /^Language/ }).textContent).toBe("Français");
    expect(useApp.getState().settings.data?.language).toBe("fr");
  });
});
