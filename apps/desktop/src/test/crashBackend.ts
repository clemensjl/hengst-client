// Test helper: a fake backend for the instance list and the crash commands, on top of `mockIPC`.
// It records every call and lets a test decide what the analysis and the export answer.
import { mockIPC } from "@tauri-apps/api/mocks";
import type { CrashExportResult } from "@/ipc/bindings/CrashExportResult";
import type { CrashFindingDto } from "@/ipc/bindings/CrashFindingDto";
import type { CrashReportDto } from "@/ipc/bindings/CrashReportDto";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { Call } from "./instancesBackend";

export { deferred, err, instance } from "./instancesBackend";

export const REPORT_FILE = "crash-2026-12-06_14.05.11-client.txt";

/** A report from one crash report and the game log of instance `alpha`, with `findings`. */
export const report = (
  findings: CrashFindingDto[],
  extra: Partial<CrashReportDto> = {},
): CrashReportDto => ({
  sources: [
    { kind: "crashReport", name: REPORT_FILE, modified: 1_796_000_000 },
    { kind: "gameLog", name: "latest.log", modified: 1_796_000_100 },
  ],
  findings,
  logFile: "instances/alpha/logs/latest.log",
  ...extra,
});

export function crashBackend(instances: InstanceDto[], answer: CrashReportDto = report([])) {
  const calls: Call[] = [];
  const b = {
    calls,
    instances,
    report: answer,
    analyzeFails: null as ErrorDto | null,
    /** Held until resolved: `crash_analyze` answers only then. */
    analyzeGate: null as Promise<void> | null,
    exportAnswer: { kind: "saved" } as CrashExportResult,
    exportFails: null as ErrorDto | null,
    /** Held until resolved: `crash_export` answers only then. */
    exportGate: null as Promise<void> | null,
    openFails: null as ErrorDto | null,
    count: (cmd: string) => calls.filter((c) => c.cmd === cmd).length,
    of: (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args),
  };
  mockIPC(async (cmd, payload) => {
    const args = (payload ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args });
    switch (cmd) {
      case "instances_list":
        return { instances: b.instances, incomplete: false };
      case "crash_analyze":
        if (b.analyzeGate) await b.analyzeGate;
        if (b.analyzeFails) throw b.analyzeFails;
        return b.report;
      case "crash_export":
        if (b.exportGate) await b.exportGate;
        if (b.exportFails) throw b.exportFails;
        return b.exportAnswer;
      case "open_location":
        if (b.openFails) throw b.openFails;
        return;
      default:
        return;
    }
  });
  return b;
}
