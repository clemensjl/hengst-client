import { clearMocks } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { InstancesView } from "@/features/instances/InstancesView";
import { initI18n } from "@/i18n";
import { useApp } from "@/stores/app";
import { crashBackend, deferred, err, instance, report, REPORT_FILE } from "@/test/crashBackend";
import { sourceTime } from "./CrashDialog";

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

const MISSING = report([
  {
    cause: { kind: "missingDependency", mods: ["fabric-api", "cloth-config"] },
    evidence: "\t - Install fabric-api, any version.",
  },
  { cause: { kind: "outOfMemory" }, evidence: "java.lang.OutOfMemoryError: Java heap space" },
]);

async function show(
  answer = MISSING,
  setup?: (b: ReturnType<typeof crashBackend>) => void,
  name = "Alpha",
) {
  const b = crashBackend(
    [
      instance("alpha", { name, selected: true }),
      instance("bad", { name: "Bad", status: "broken", game: "" }),
    ],
    answer,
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

async function openCrash(name = "Alpha") {
  const menu = await openMenu(name);
  fireEvent.click(within(menu).getByRole("menuitem", { name: "Crash cause…" }));
  return screen.findByRole("dialog");
}

const dialog = () => screen.getByRole("dialog");
const button = (name: string) => within(dialog()).getByRole("button", { name });
const causes = () =>
  within(within(dialog()).getByRole("list", { name: "Causes" })).getAllByRole("listitem");

describe("Crash cause entry", () => {
  it("sits in the row menu after Backups, for readable instances only", async () => {
    await show();
    const menu = await openMenu("Alpha");
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((i) => i.textContent),
    ).toEqual(["Open folder", "Backups…", "Crash cause…", "Servers…", "Delete"]);
    fireEvent.keyDown(menu, { key: "Escape" });
    const broken = await openMenu("Bad");
    expect(within(broken).queryByRole("menuitem", { name: "Crash cause…" })).toBeNull();
  });
});

describe("Crash dialog", () => {
  it("analyzes once on opening and shows each cause with its hint, mods and evidence", async () => {
    const b = await show();
    const d = await openCrash();
    expect(within(d).getByRole("heading", { name: "Crash cause of ⁨Alpha⁩" })).toBeTruthy();
    await waitFor(() => expect(causes()).toHaveLength(2));
    expect(b.of("crash_analyze")).toEqual([{ instance: "alpha" }]);
    const [missing, memory] = causes();
    expect(
      within(missing).getByRole("heading", { name: "Required mods are missing" }),
    ).toBeTruthy();
    expect(
      within(missing).getByText(
        "Missing: ⁨fabric-api⁩ and ⁨cloth-config⁩. Install them for this game version and loader.",
      ),
    ).toBeTruthy();
    const line = within(missing).getByRole("region", { name: "Line from the file" });
    expect(line.textContent).toBe("\t - Install fabric-api, any version.");
    expect(line.className).toContain("font-mono");
    expect(line.className).toContain("max-h-40");
    expect(
      within(memory).getByRole("heading", { name: "The game ran out of memory" }),
    ).toBeTruthy();
    expect(within(memory).getByText("Give the instance more memory or remove mods.")).toBeTruthy();
    // The files read: name and time, never a folder.
    const files = within(dialog()).getByRole("list", { name: "Files read" });
    expect(
      within(files)
        .getAllByRole("listitem")
        .map((i) => i.textContent),
    ).toEqual([
      `${REPORT_FILE}, ${sourceTime(1_796_000_000, "en", Date.now())}`,
      `latest.log, ${sourceTime(1_796_000_100, "en", Date.now())}`,
    ]);
    // One primary: "Save report…"; "Open log file" next to it.
    expect(button("Save report…").getAttribute("data-variant")).toBe("primary");
    expect(button("Open log file").getAttribute("data-variant")).toBe("secondary");
    await act(async () => {});
    expect(b.count("crash_analyze")).toBe(1);
  });

  it("words the Java versions and the Java cause without versions", async () => {
    await show(
      report([
        {
          cause: { kind: "wrongJava", needed: 21, running: 8 },
          evidence: "UnsupportedClassVersionError",
        },
      ]),
    );
    await openCrash();
    await waitFor(() => expect(causes()).toHaveLength(1));
    expect(within(dialog()).getByText(/The game or a mod needs Java 21 or newer/)).toBeTruthy();
    cleanup();
    await show(
      report([{ cause: { kind: "wrongJava", needed: null, running: 25 }, evidence: null }]),
    );
    await openCrash();
    expect(await within(dialog()).findByText(/does not work with Java 25/)).toBeTruthy();
    expect(within(dialog()).queryByRole("region", { name: "Line from the file" })).toBeNull();
  });

  it("names at most ten mods and counts the rest", async () => {
    const mods = Array.from({ length: 12 }, (_, i) => `mod-${i + 1}`);
    await show(report([{ cause: { kind: "incompatibleMods", mods }, evidence: null }]));
    await openCrash();
    await waitFor(() => expect(causes()).toHaveLength(1));
    const text = causes()[0].textContent!;
    expect(text).toContain("⁨mod-10⁩, and 2 more do not work together.");
    expect(text).not.toContain("mod-11");
  });

  it("a crash without a known pattern says so and quotes the report's description", async () => {
    await show(
      report([
        {
          cause: { kind: "unknown", description: "Ticking entity" },
          evidence: "java.lang.NullPointerException",
        },
      ]),
    );
    await openCrash();
    expect(
      await within(dialog()).findByRole("heading", { name: "No known cause found" }),
    ).toBeTruthy();
    expect(within(dialog()).getByText("The crash report says: ⁨Ticking entity⁩")).toBeTruthy();
    expect(within(dialog()).getByText("java.lang.NullPointerException")).toBeTruthy();
  });

  it("files without a finding point to the log", async () => {
    await show(report([]));
    await openCrash();
    expect(
      await within(dialog()).findByRole("heading", { name: "No known cause found" }),
    ).toBeTruthy();
    expect(within(dialog()).getByText(/The log shows what happened/)).toBeTruthy();
    expect(button("Save report…")).toBeTruthy();
  });

  it("an instance without crash files has its own empty state and nothing to save", async () => {
    await show(report([], { sources: [], logFile: null }));
    await openCrash();
    expect(
      await within(dialog()).findByRole("heading", {
        name: "No crash report for this instance",
      }),
    ).toBeTruthy();
    expect(within(dialog()).queryByRole("button", { name: "Save report…" })).toBeNull();
    expect(within(dialog()).queryByRole("button", { name: "Open log file" })).toBeNull();
    // The footer still has a way out.
    expect(within(dialog()).getAllByRole("button", { name: "Close" }).length).toBe(2);
  });

  it("shows skeletons only after 200 ms, then a failed analysis with Try again", async () => {
    const gate = deferred();
    const b = await show(undefined, (b) => {
      b.analyzeGate = gate.promise;
      b.analyzeFails = err("fileSystem");
    });
    const d = await openCrash();
    expect(d.querySelector('[data-slot="skeleton"]')).toBeNull();
    await waitFor(() => expect(d.querySelector('[data-slot="skeleton"]')).not.toBeNull());
    gate.resolve();
    expect(await within(d).findByText("Try again")).toBeTruthy();
    b.analyzeGate = null;
    b.analyzeFails = null;
    fireEvent.click(button("Try again"));
    await waitFor(() => expect(causes()).toHaveLength(2));
    expect(b.count("crash_analyze")).toBe(2);
  });

  it("saves the report once per click and says so", async () => {
    const gate = deferred();
    const b = await show(undefined, (b) => {
      b.exportGate = gate.promise;
    });
    await openCrash();
    await waitFor(() => expect(causes()).toHaveLength(2));
    const save = button("Save report…");
    fireEvent.click(save);
    fireEvent.click(save);
    await waitFor(() => expect(b.count("crash_export")).toBe(1));
    expect(b.of("crash_export")).toEqual([{ instance: "alpha" }]);
    expect(button("Saving…").getAttribute("aria-disabled")).toBe("true");
    gate.resolve();
    await waitFor(() => expect(toast).toHaveBeenCalledWith("Report saved"));
    expect(button("Save report…").getAttribute("aria-disabled")).toBeNull();
  });

  it("a closed save dialog says nothing; a failed save shows why", async () => {
    const b = await show(undefined, (b) => {
      b.exportAnswer = { kind: "cancelled" };
    });
    await openCrash();
    await waitFor(() => expect(causes()).toHaveLength(2));
    fireEvent.click(button("Save report…"));
    await waitFor(() => expect(b.count("crash_export")).toBe(1));
    await act(async () => {});
    expect(toast).not.toHaveBeenCalled();
    expect(within(dialog()).queryByRole("alert")).toBeNull();
    b.exportFails = err("fileSystem");
    fireEvent.click(button("Save report…"));
    expect(await within(dialog()).findByRole("alert")).toBeTruthy();
    expect(toast).not.toHaveBeenCalled();
  });

  it("opens the game log through the path the analysis gave; a refusal shows inline", async () => {
    const b = await show();
    await openCrash();
    await waitFor(() => expect(causes()).toHaveLength(2));
    fireEvent.click(button("Open log file"));
    await waitFor(() =>
      expect(b.of("open_location")).toEqual([
        { target: { kind: "logFile", path: "instances/alpha/logs/latest.log" } },
      ]),
    );
    b.openFails = err("openFailed");
    fireEvent.click(button("Open log file"));
    expect(await within(dialog()).findByText("The log file could not be opened.")).toBeTruthy();
  });

  it("without a game log there is no Open log file", async () => {
    await show(report([], { logFile: null }));
    await openCrash();
    await within(dialog()).findByRole("heading", { name: "No known cause found" });
    expect(within(dialog()).queryByRole("button", { name: "Open log file" })).toBeNull();
    expect(button("Save report…")).toBeTruthy();
  });

  it("text from the files stays plain text", async () => {
    await show(
      report([
        {
          cause: { kind: "duplicateMod", mods: ["<b>evil</b>"] },
          evidence: "<img src=x onerror=alert(1)>",
        },
      ]),
    );
    await openCrash();
    await waitFor(() => expect(causes()).toHaveLength(1));
    expect(dialog().querySelector("b, img")).toBeNull();
    expect(within(dialog()).getByText("<img src=x onerror=alert(1)>")).toBeTruthy();
    expect(causes()[0].textContent).toContain("⁨<b>evil</b>⁩");
  });

  it("closing returns focus to the row's action button", async () => {
    await show();
    await openCrash();
    await waitFor(() => expect(causes()).toHaveLength(2));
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
    await show(undefined, undefined, long);
    const d = await openCrash(long);
    expect(d.querySelector("b")).toBeNull();
    expect(within(d).getByRole("heading", { name: `Crash cause of ⁨${long}⁩` })).toBeTruthy();
  });
});

describe("sourceTime", () => {
  it("is the time alone today and date and time before", () => {
    const now = Date.UTC(2026, 11, 6, 15, 0);
    const today = Date.UTC(2026, 11, 6, 13, 5) / 1000;
    expect(sourceTime(today, "en", now)).toBe(
      new Intl.DateTimeFormat("en", { timeStyle: "short" }).format(new Date(today * 1000)),
    );
    const before = Date.UTC(2026, 11, 1, 13, 5) / 1000;
    expect(sourceTime(before, "en", now)).toBe(
      new Intl.DateTimeFormat("en", { dateStyle: "medium", timeStyle: "short" }).format(
        new Date(before * 1000),
      ),
    );
    expect(sourceTime(null, "en", now)).toBe("");
  });
});
