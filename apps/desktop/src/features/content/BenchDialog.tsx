import { CircleAlertIcon, InfoIcon, LoaderCircleIcon } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Segments } from "@/components/Segments";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogTitle,
} from "@/components/ui/dialog";
import { describeError } from "@/features/errors/errorCopy";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import type { BenchEnvironmentDto } from "@/ipc/bindings/BenchEnvironmentDto";
import type { BenchEvent } from "@/ipc/bindings/BenchEvent";
import type { BenchReportDto } from "@/ipc/bindings/BenchReportDto";
import type { BenchRunDto } from "@/ipc/bindings/BenchRunDto";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { ProfileIdDto } from "@/ipc/bindings/ProfileIdDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate } from "@/lib/bidi";

/** Minutes per run (start, 30 s warm-up, 60 s measuring, exit), DESIGN.md 11.18. */
const MINUTES_PER_RUN = 2.5;
const ROUNDS = ["1", "2", "3", "4", "5"] as const;
type Rounds = (typeof ROUNDS)[number];

/** About how long a measurement takes: every round plus the world-creating run, per profile. */
export function estimateMinutes(profiles: number, rounds: number): number {
  return Math.ceil(profiles * (rounds + 1) * MINUTES_PER_RUN);
}

interface Ended {
  index: number;
  profile: ProfileIdDto;
  run: BenchRunDto;
}

interface Running {
  op: number | null;
  total: number;
  /** The live status line. */
  status: string;
  ended: Ended[];
}

/**
 * DESIGN.md 11.18 "Measure": profiles and rounds, then the runs one by one with their outcome (never
 * a number), then the medians of the counted runs with the conditions. Width 560.
 */
export function BenchDialog({
  instance,
  profiles,
  returnTo,
  onClosed,
}: {
  instance: InstanceDto;
  profiles: ProfileIdDto[];
  returnTo: HTMLElement;
  onClosed: () => void;
}) {
  const { t, i18n } = useTranslation();
  const ids = {
    profiles: useId(),
    rounds: useId(),
    noProfile: useId(),
  };
  const [open, setOpen] = useState(true);
  const [chosen, setChosen] = useState<ProfileIdDto[]>(profiles);
  const [rounds, setRounds] = useState<Rounds>("3");
  const [running, setRunning] = useState<Running | null>(null);
  const [report, setReport] = useState<BenchReportDto | null>(null);
  const [notice, setNotice] = useState<ErrorDto | "cancelled" | null>(null);
  const [copyFailed, setCopyFailed] = useState(false);
  const starting = useRef(false);
  const resultHeading = useRef<HTMLHeadingElement>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const cancelledLine = useRef<HTMLParagraphElement>(null);
  // The button that had focus is gone after the change: focus moves to what replaced it.
  useEffect(() => {
    if (report) resultHeading.current?.focus();
  }, [report]);
  useEffect(() => {
    if (notice === "cancelled") cancelledLine.current?.focus();
  }, [notice]);

  const profileName = (p: ProfileIdDto) => t(`profile.${p}`);
  const none = chosen.length === 0;

  const onEvent = (e: BenchEvent) => {
    if (!mounted.current) return;
    switch (e.event) {
      case "preparing":
        setRunning((r) => r && { ...r, op: e.data.op, total: e.data.totalRuns });
        return;
      case "setup":
        setRunning(
          (r) => r && { ...r, status: t("bench.setup", { profile: profileName(e.data.profile) }) },
        );
        return;
      case "runStarted": {
        const { index, total, profile, first } = e.data;
        const status = t(first ? "bench.runFirst" : "bench.run", {
          index,
          total,
          profile: profileName(profile),
        });
        setRunning((r) => r && { ...r, total, status });
        return;
      }
      case "runEnded": {
        const { index, profile, run } = e.data;
        setRunning((r) => r && { ...r, ended: [...r.ended, { index, profile, run }] });
        return;
      }
      case "finished":
        setRunning(null);
        setReport(e.data.report);
        return;
      case "failed":
        setRunning(null);
        setNotice(e.data.error);
        return;
      case "cancelled":
        setRunning(null);
        setNotice("cancelled");
        return;
    }
  };

  const start = async () => {
    // Before the first await: a double click starts once.
    if (none || running || starting.current) return;
    starting.current = true;
    setNotice(null);
    setRunning({ op: null, total: 0, status: "", ended: [] });
    try {
      // In the order the dialog lists them.
      const asked = profiles.filter((p) => chosen.includes(p));
      await api.benchStart(instance.id, asked, Number(rounds), onEvent);
    } catch (e) {
      if (mounted.current) {
        setRunning(null);
        setNotice(errorOf(e));
      }
    } finally {
      starting.current = false;
    }
  };

  const cancel = () => {
    if (running?.op != null) api.benchCancel(running.op).catch(() => {});
  };

  const copy = async () => {
    if (!report) return;
    try {
      await navigator.clipboard.writeText(report.text);
      setCopyFailed(false);
      toast(t("bench.copied"));
    } catch {
      setCopyFailed(true);
    }
  };

  const runLine = (e: Ended) => {
    const base = { index: e.index, profile: profileName(e.profile) };
    switch (e.run.kind) {
      case "counted":
        return t("bench.ended.counted", base);
      case "firstRun":
        return t("bench.ended.firstRun", base);
      case "invalid":
        return t("bench.ended.invalid", {
          ...base,
          reasons: e.run.problems.map((p) => t(`bench.problem.${p}`)).join(", "),
        });
      case "failed":
        return t("bench.ended.failed", { ...base, error: describeError(e.run.error, t).title });
    }
  };

  const number = new Intl.NumberFormat(i18n.language, {
    minimumFractionDigits: 1,
    maximumFractionDigits: 1,
  });
  const figure = (v: number | null) => (v === null ? "–" : number.format(v));
  const megabytes = (v: number | null) =>
    v === null ? t("bench.unknown") : `${new Intl.NumberFormat(i18n.language).format(v)} MB`;
  const conditions = (env: BenchEnvironmentDto) =>
    t("bench.conditions", {
      cpu: isolate(env.cpu),
      ram: megabytes(env.ramMb),
      renderer: isolate(env.renderer),
      java: isolate(env.java),
      gc: isolate(env.gc.join(", ")),
      memory: megabytes(env.maxMemoryMb),
    });

  return (
    <Dialog
      open={open}
      onOpenChange={(next, details) => {
        // While it measures the dialog stays; "Cancel measuring" is the way out.
        if (!next && (running || details.reason === "outside-press")) details.cancel();
        else if (!next) setOpen(false);
      }}
      onOpenChangeComplete={(isOpen) => !isOpen && onClosed()}
    >
      <DialogContent
        className="w-140"
        closeLabel={t("common.close")}
        closeBusyReason={running ? t("bench.closeBusy") : undefined}
        finalFocus={() => returnTo}
      >
        <DialogTitle>{t("bench.title", { name: isolate(instance.name) })}</DialogTitle>
        <DialogBody className="flex flex-col gap-4">
          {report ? (
            <div className="flex flex-col gap-3">
              <h3
                ref={resultHeading}
                tabIndex={-1}
                className="text-body font-semibold outline-none"
              >
                {t("bench.result")}
              </h3>
              <table className="w-full text-small tabular-nums">
                <caption className="sr-only">{t("bench.caption")}</caption>
                <thead>
                  <tr className="text-left text-muted-foreground">
                    <th scope="col" className="py-1 pr-3 font-normal">
                      {t("bench.column.profile")}
                    </th>
                    <th scope="col" className="py-1 pr-3 font-normal">
                      {t("bench.column.runs")}
                    </th>
                    <th scope="col" className="py-1 pr-3 text-right font-normal">
                      {t("bench.column.avgFps")}
                    </th>
                    <th scope="col" className="py-1 pr-3 text-right font-normal">
                      {t("bench.column.low")}
                    </th>
                    <th scope="col" className="py-1 pr-3 text-right font-normal">
                      {t("bench.column.median")}
                    </th>
                    <th scope="col" className="py-1 text-right font-normal">
                      {t("bench.column.p99")}
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {report.rows.map((r) => (
                    <tr key={r.profile} className="border-t border-border">
                      <td className="py-2 pr-3">{profileName(r.profile)}</td>
                      <td className="py-2 pr-3">
                        {r.invalid > 0
                          ? t("bench.countedInvalid", { counted: r.counted, invalid: r.invalid })
                          : t("bench.counted", { counted: r.counted })}
                      </td>
                      <td className="py-2 pr-3 text-right">{figure(r.avgFps)}</td>
                      <td className="py-2 pr-3 text-right">{figure(r.onePercentLowFps)}</td>
                      <td className="py-2 pr-3 text-right">{figure(r.medianFrameMs)}</td>
                      <td className="py-2 text-right">{figure(r.p99FrameMs)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {report.environment && (
                <p className="text-small text-muted-foreground [overflow-wrap:anywhere]">
                  {conditions(report.environment)}
                </p>
              )}
              {copyFailed && (
                <p role="alert" className="flex items-center gap-2 text-small text-danger">
                  <CircleAlertIcon className="size-4 shrink-0" aria-hidden="true" />
                  {t("bench.copyFailed")}
                </p>
              )}
            </div>
          ) : running ? (
            <div className="flex flex-col gap-3">
              <p role="status" className="text-body">
                {running.status}
              </p>
              <progress
                className="h-2 w-full"
                aria-label={t("bench.progress")}
                value={running.ended.length}
                max={Math.max(running.total, 1)}
              />
              <p className="text-small text-muted-foreground">{t("bench.keepInFront")}</p>
              {running.ended.length > 0 && (
                <ol className="flex flex-col gap-1 text-small">
                  {running.ended.map((e) => (
                    <li key={e.index}>{runLine(e)}</li>
                  ))}
                </ol>
              )}
            </div>
          ) : (
            <>
              {notice === "cancelled" && (
                <p
                  ref={cancelledLine}
                  tabIndex={-1}
                  className="text-small text-muted-foreground outline-none"
                >
                  {t("bench.cancelled")}
                </p>
              )}
              <fieldset className="flex flex-col gap-2">
                <legend id={ids.profiles} className="mb-2 text-label">
                  {t("bench.profiles")}
                </legend>
                {profiles.map((p) => (
                  <label key={p} className="flex h-10 items-center gap-2 text-small select-none">
                    <Checkbox
                      checked={chosen.includes(p)}
                      onCheckedChange={(checked) =>
                        setChosen((c) =>
                          checked === true
                            ? [...c.filter((x) => x !== p), p]
                            : c.filter((x) => x !== p),
                        )
                      }
                    />
                    {profileName(p)}
                  </label>
                ))}
              </fieldset>
              <div className="flex flex-col gap-2">
                <span id={ids.rounds} className="text-label">
                  {t("bench.rounds")}
                </span>
                <Segments
                  value={rounds}
                  options={ROUNDS.map((r) => ({ value: r, label: r }))}
                  onChange={setRounds}
                  labelledBy={ids.rounds}
                  className="flex flex-wrap gap-2"
                />
              </div>
              <div className="flex gap-2 text-small text-muted-foreground">
                <InfoIcon className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
                <div className="flex flex-col gap-1">
                  <p>
                    {t("bench.duration", {
                      minutes: estimateMinutes(Math.max(chosen.length, 1), Number(rounds)),
                    })}
                  </p>
                  <p>{t("bench.handsOff")}</p>
                </div>
              </div>
              {none && (
                <p id={ids.noProfile} className="text-small text-muted-foreground">
                  {t("bench.noProfile")}
                </p>
              )}
              {notice && notice !== "cancelled" && <ErrorPanel error={notice} autoFocus />}
            </>
          )}
        </DialogBody>
        <DialogFooter>
          {report ? (
            <>
              <Button onClick={() => void copy()}>{t("bench.copy")}</Button>
              <Button variant="primary" onClick={() => setOpen(false)}>
                {t("common.close")}
              </Button>
            </>
          ) : running ? (
            <>
              <Button aria-disabled={running.op === null || undefined} onClick={cancel}>
                {t("bench.cancel")}
              </Button>
              <Button variant="primary" aria-disabled>
                <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />
                {t("bench.measuring")}
              </Button>
            </>
          ) : (
            <>
              <Button onClick={() => setOpen(false)}>{t("common.cancel")}</Button>
              <Button
                variant="primary"
                aria-disabled={none || undefined}
                aria-describedby={none ? ids.noProfile : undefined}
                onClick={() => void start()}
              >
                {t("bench.start")}
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
