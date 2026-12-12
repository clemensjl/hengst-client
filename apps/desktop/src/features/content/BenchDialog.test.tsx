import { clearMocks } from "@tauri-apps/api/mocks";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { VirtuosoMockContext } from "react-virtuoso";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@/components/ui/tooltip";
import { initI18n } from "@/i18n";
import type { BenchEvent } from "@/ipc/bindings/BenchEvent";
import type { BenchReportDto } from "@/ipc/bindings/BenchReportDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import { useApp } from "@/stores/app";
import { contentBackend, err, fabric } from "@/test/contentBackend";
import { estimateMinutes } from "./BenchDialog";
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

type Backend = ReturnType<typeof contentBackend>;

function show(tune: (b: Backend) => void = () => {}, list?: InstanceDto[]) {
  const b = contentBackend(list ?? [fabric("mods", { selected: true, name: "Survival" })]);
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

const measurable = (b: Backend) => {
  b.benchOffer = () => ({ kind: "available", profiles: ["vanilla", "balanced", "maxFps"] });
};
const measureButton = () => screen.findByRole("button", { name: "Measure…" });
const dialog = () => screen.getByRole("dialog");
const button = (name: string | RegExp) => within(dialog()).getByRole("button", { name });
const primary = () =>
  within(dialog())
    .getAllByRole("button")
    .find((b) => b.getAttribute("data-variant") === "primary")!;
const plain = (s: string | null) => (s ?? "").replace(/[⁦-⁩]/g, "");
const send = (b: Backend, e: BenchEvent) => act(() => b.bench().onmessage?.(e));

async function openDialog(tune: (b: Backend) => void = measurable, name = "Measure…") {
  const b = show(tune);
  fireEvent.click(await screen.findByRole("button", { name }));
  await screen.findByRole("dialog");
  return b;
}

async function start(b: Backend) {
  fireEvent.click(button("Start measuring"));
  await waitFor(() => expect(b.count("bench_start")).toBe(1));
  send(b, { event: "preparing", data: { op: 7, totalRuns: 4 } });
}

const report: BenchReportDto = {
  rows: [
    {
      profile: "vanilla",
      counted: 3,
      invalid: 0,
      avgFps: 120.04,
      onePercentLowFps: 61.5,
      medianFrameMs: 8.2,
      p99FrameMs: 17.94,
    },
    {
      profile: "maxFps",
      counted: 0,
      invalid: 3,
      avgFps: null,
      onePercentLowFps: null,
      medianFrameMs: null,
      p99FrameMs: null,
    },
  ],
  environment: {
    cpu: "Test CPU",
    ramMb: 16384,
    renderer: "Test GPU",
    java: "21.0.5",
    gc: ["G1 Young Generation"],
    maxMemoryMb: 4096,
  },
  text: "| Profile | HUD | Runs |\nCPU: Test CPU\n",
};

describe("measure button", () => {
  it("shows only for a pair the bench mode covers", async () => {
    const b = show();
    await screen.findByText("Profile: none");
    await waitFor(() => expect(b.count("bench_offer")).toBe(1));
    expect(screen.queryByRole("button", { name: "Measure…" })).toBeNull();
    cleanup();
    show(measurable);
    expect((await measureButton()).getAttribute("aria-disabled")).toBeNull();
  });

  it("is inert with its reason while this build ships no Hengst mod for the pair", async () => {
    show((b) => {
      b.benchOffer = () => ({ kind: "noJar" });
    });
    const open = await measureButton();
    expect(open.getAttribute("aria-disabled")).toBe("true");
    const reason = document.getElementById(open.getAttribute("aria-describedby") ?? "");
    expect(reason?.textContent).toBe(
      "Measuring works here once this build ships the Hengst mod for 1.21.11.",
    );
    fireEvent.click(open);
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("shows even without a profile range", async () => {
    show((b) => {
      measurable(b);
      b.benchOffer = () => ({ kind: "available", profiles: ["vanilla"] });
      b.profiles = () => ({ range: null, available: ["vanilla"], current: null });
    });
    expect(await measureButton()).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Apply profile…" })).toBeNull();
  });
});

describe("measure dialog", () => {
  it("estimates the duration from profiles and rounds", async () => {
    expect(estimateMinutes(3, 3)).toBe(30);
    expect(estimateMinutes(1, 1)).toBe(5);
    await openDialog();
    expect(within(dialog()).getByText(/Takes about 30 minutes/)).toBeTruthy();
    expect(within(dialog()).getByText(/game window has to stay in front/)).toBeTruthy();
    fireEvent.click(within(dialog()).getByRole("checkbox", { name: "Balanced" }));
    expect(within(dialog()).getByText(/Takes about 20 minutes/)).toBeTruthy();
    fireEvent.click(within(dialog()).getByRole("radio", { name: "1" }));
    expect(within(dialog()).getByText(/Takes about 10 minutes/)).toBeTruthy();
  });

  it("needs a profile before it starts", async () => {
    const b = await openDialog();
    for (const name of ["Vanilla", "Balanced", "Max FPS"])
      fireEvent.click(within(dialog()).getByRole("checkbox", { name }));
    const go = button("Start measuring");
    expect(go.getAttribute("aria-disabled")).toBe("true");
    expect(document.getElementById(go.getAttribute("aria-describedby") ?? "")?.textContent).toBe(
      "Choose at least one profile.",
    );
    fireEvent.click(go);
    await act(async () => {});
    expect(b.count("bench_start")).toBe(0);
  });

  it("starts once with the chosen profiles and rounds and shows progress per run", async () => {
    const b = await openDialog();
    fireEvent.click(within(dialog()).getByRole("checkbox", { name: "Balanced" }));
    fireEvent.click(within(dialog()).getByRole("radio", { name: "1" }));
    const go = button("Start measuring");
    fireEvent.click(go);
    fireEvent.click(go);
    await waitFor(() => expect(b.count("bench_start")).toBe(1));
    expect(b.of("bench_start")[0]).toMatchObject({
      instance: "mods",
      profiles: ["vanilla", "maxFps"],
      runs: 1,
    });
    send(b, { event: "preparing", data: { op: 7, totalRuns: 4 } });
    const status = within(dialog()).getByRole("status");
    send(b, { event: "setup", data: { profile: "vanilla" } });
    expect(status.textContent).toBe("Preparing the instance for Vanilla…");
    send(b, {
      event: "runStarted",
      data: { index: 1, total: 4, profile: "vanilla", first: true },
    });
    expect(status.textContent).toBe("Run 1 of 4: Vanilla (creates the world, does not count)");
    expect(within(dialog()).getByText("Keep the game window in front.")).toBeTruthy();
    send(b, {
      event: "runEnded",
      data: { index: 1, total: 4, profile: "vanilla", run: { kind: "firstRun" } },
    });
    send(b, {
      event: "runStarted",
      data: { index: 2, total: 4, profile: "maxFps", first: false },
    });
    expect(status.textContent).toBe("Run 2 of 4: Max FPS");
    send(b, {
      event: "runEnded",
      data: {
        index: 2,
        total: 4,
        profile: "maxFps",
        run: { kind: "invalid", problems: ["notForeground", "screenOpened"] },
      },
    });
    send(b, {
      event: "runEnded",
      data: {
        index: 3,
        total: 4,
        profile: "maxFps",
        run: { kind: "failed", error: err("noJavaRuntime") },
      },
    });
    const progress = within(dialog()).getByRole("progressbar", { name: "Measuring progress" });
    expect(progress.getAttribute("value")).toBe("3");
    expect(progress.getAttribute("max")).toBe("4");
    const runs = within(dialog()).getByRole("list");
    expect(
      within(runs)
        .getAllByRole("listitem")
        .map((l) => plain(l.textContent)),
    ).toEqual([
      "Run 1, Vanilla: creates the world",
      "Run 2, Max FPS: does not count: game window not in front, a screen was opened",
      expect.stringMatching(/^Run 3, Max FPS: failed: .+/),
    ]);
    // While it measures: no closing, Cancel is the way out.
    expect(button("Measuring…").getAttribute("aria-disabled")).toBe("true");
    fireEvent.keyDown(dialog(), { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeTruthy();
  });

  it("shows medians with run counts and the conditions, and copies the result", async () => {
    const written: string[] = [];
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText: (t: string) => (written.push(t), Promise.resolve()) },
      configurable: true,
    });
    const b = await openDialog();
    await start(b);
    send(b, { event: "finished", data: { report } });
    const table = within(dialog()).getByRole("table");
    const rows = within(table)
      .getAllByRole("row")
      .map((r) =>
        within(r)
          .queryAllByRole("cell")
          .map((c) => plain(c.textContent)),
      )
      .filter((r) => r.length > 0);
    expect(rows).toEqual([
      ["Vanilla", "3 counted", "120.0", "61.5", "8.2", "17.9"],
      ["Max FPS", "0 counted, 3 invalid", "–", "–", "–", "–"],
    ]);
    expect(plain(within(dialog()).getByText(/^CPU:/).textContent)).toBe(
      "CPU: Test CPU · RAM: 16,384 MB · Graphics: Test GPU · Java 21.0.5 · GC: G1 Young Generation · Max memory: 4,096 MB",
    );
    fireEvent.click(button("Copy result"));
    await waitFor(() => expect(written).toEqual([report.text]));
    expect(toast).toHaveBeenCalledWith("Result copied");
    fireEvent.click(primary());
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("cancels through the backend and shows no figures", async () => {
    const b = await openDialog();
    await start(b);
    send(b, {
      event: "runStarted",
      data: { index: 1, total: 4, profile: "vanilla", first: true },
    });
    fireEvent.click(button("Cancel measuring"));
    await waitFor(() => expect(b.of("bench_cancel")).toEqual([{ op: 7 }]));
    send(b, { event: "cancelled" });
    expect(
      within(dialog()).getByText(
        "The measurement was canceled. Without a complete measurement Hengst Client shows no figures.",
      ),
    ).toBeTruthy();
    await waitFor(() =>
      expect(document.activeElement?.textContent).toContain("The measurement was canceled."),
    );
    expect(within(dialog()).queryByRole("table")).toBeNull();
    expect(button("Start measuring").getAttribute("aria-disabled")).toBeNull();
  });

  it("a refused start shows its error and can be tried again", async () => {
    const b = await openDialog((b) => {
      measurable(b);
      b.benchStartFails = err("busy");
    });
    fireEvent.click(button("Start measuring"));
    await waitFor(() => expect(b.count("bench_start")).toBe(1));
    expect(await within(dialog()).findByRole("alert")).toBeTruthy();
    expect(button("Start measuring").getAttribute("aria-disabled")).toBeNull();
  });

  it("speaks German", async () => {
    initI18n("de", "de-AT");
    await openDialog(measurable, "Messen…");
    expect(plain(within(dialog()).getByRole("heading").textContent)).toBe("Survival messen");
    expect(within(dialog()).getByText(/Dauert etwa 30 Minuten/)).toBeTruthy();
    expect(button("Messung starten")).toBeTruthy();
  });
});
