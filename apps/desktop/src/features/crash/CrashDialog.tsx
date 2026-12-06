import { CircleAlertIcon, LoaderCircleIcon } from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { TFunction } from "i18next";
import { toast } from "sonner";
import { Delayed } from "@/components/Delayed";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogTitle,
} from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import type { CrashCauseDto } from "@/ipc/bindings/CrashCauseDto";
import type { CrashFindingDto } from "@/ipc/bindings/CrashFindingDto";
import type { CrashReportDto } from "@/ipc/bindings/CrashReportDto";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate } from "@/lib/bidi";

/** Mods named in a hint; more are counted ("and 2 more"). */
const MAX_MODS = 10;

type Analysis =
  | { status: "loading" }
  | { status: "ready"; report: CrashReportDto }
  | { status: "error"; error: ErrorDto };

/**
 * When a source file last changed: the time alone today, date and time before (DESIGN.md 3.3).
 * `now` in Unix ms.
 */
export function sourceTime(secs: number | null, lang: string, now: number): string {
  if (secs === null) return "";
  const at = new Date(secs * 1000);
  const today = new Date(now).toDateString() === at.toDateString();
  return new Intl.DateTimeFormat(
    lang,
    today ? { timeStyle: "short" } : { dateStyle: "medium", timeStyle: "short" },
  ).format(at);
}

/** Mod names from a log as one isolated, language-aware list. */
function modList(mods: string[], lang: string, t: TFunction): string {
  const shown = mods.slice(0, MAX_MODS).map(isolate);
  const rest = mods.length - shown.length;
  if (rest > 0) shown.push(t("crash.moreMods", { count: rest }));
  return new Intl.ListFormat(lang, { type: "conjunction" }).format(shown);
}

/** Title and hint of a cause, in the app's words (the core's English hints are for the CLI). */
function causeCopy(cause: CrashCauseDto, lang: string, t: TFunction) {
  switch (cause.kind) {
    case "wrongJava": {
      const body =
        cause.needed !== null
          ? t("crash.cause.wrongJava.needed", { version: cause.needed })
          : cause.running !== null
            ? t("crash.cause.wrongJava.running", { version: cause.running })
            : t("crash.cause.wrongJava.body");
      return { title: t("crash.cause.wrongJava.title"), body };
    }
    case "missingDependency":
    case "incompatibleMods":
    case "duplicateMod":
    case "mixinConflict":
      return {
        title: t(`crash.cause.${cause.kind}.title`),
        body:
          cause.mods.length > 0
            ? t(`crash.cause.${cause.kind}.mods`, { mods: modList(cause.mods, lang, t) })
            : t(`crash.cause.${cause.kind}.body`),
      };
    case "outOfMemory":
    case "graphicsDriver":
    case "jvmCrash":
      return {
        title: t(`crash.cause.${cause.kind}.title`),
        body: t(`crash.cause.${cause.kind}.body`),
      };
    case "unknown":
      return { title: t("crash.none.title"), body: t("crash.none.body") };
  }
}

/**
 * DESIGN.md 11.20 "Crash cause": what the instance's newest crash files show, analyzed once on
 * opening. Width 560. Nothing from the files is ever HTML: names and lines are plain text.
 */
export function CrashDialog({
  instance,
  returnTo,
  onClosed,
}: {
  instance: InstanceDto;
  returnTo: HTMLElement | null;
  onClosed: () => void;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(true);
  const [analysis, setAnalysis] = useState<Analysis>({ status: "loading" });
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<ErrorDto | null>(null);
  const [openFailed, setOpenFailed] = useState(false);
  const savingRef = useRef(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const load = useCallback(async () => {
    setAnalysis({ status: "loading" });
    try {
      const report = await api.crashAnalyze(instance.id);
      if (mounted.current) setAnalysis({ status: "ready", report });
    } catch (e) {
      if (mounted.current) setAnalysis({ status: "error", error: errorOf(e) });
    }
  }, [instance.id]);
  useEffect(() => {
    void load();
  }, [load]);

  const save = async () => {
    // Before the first await: a double click opens one save dialog.
    if (savingRef.current) return;
    savingRef.current = true;
    setSaving(true);
    setSaveError(null);
    try {
      const done = await api.crashExport(instance.id);
      if (done.kind === "saved") toast(t("crash.saved"));
    } catch (e) {
      if (mounted.current) setSaveError(errorOf(e));
    } finally {
      savingRef.current = false;
      if (mounted.current) setSaving(false);
    }
  };

  const report = analysis.status === "ready" ? analysis.report : null;
  const logFile = report?.logFile ?? null;
  const openLog = () => {
    if (!logFile) return;
    setOpenFailed(false);
    // Only the path the analysis reported goes back; Rust checks it again.
    api.openLocation({ kind: "logFile", path: logFile }).catch(() => {
      if (mounted.current) setOpenFailed(true);
    });
  };
  const canSave = report !== null && report.sources.length > 0;

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => !next && setOpen(false)}
      onOpenChangeComplete={(isOpen) => !isOpen && onClosed()}
    >
      <DialogContent
        className="w-140"
        closeLabel={t("common.close")}
        finalFocus={() => returnTo ?? true}
      >
        <DialogTitle>{t("crash.title", { name: isolate(instance.name) })}</DialogTitle>
        <DialogBody className="flex flex-col gap-4">
          {analysis.status === "loading" && (
            <Delayed>
              <div className="flex flex-col gap-2" aria-hidden="true">
                <Skeleton className="h-6 w-64" />
                <Skeleton className="h-4 w-full" />
                <Skeleton className="h-16 w-full" />
              </div>
            </Delayed>
          )}
          {analysis.status === "error" && <ErrorPanel error={analysis.error} onRetry={load} />}
          {report && <ReportView report={report} />}
          {saveError && <ErrorPanel error={saveError} autoFocus />}
          {openFailed && (
            <p className="flex items-start gap-2 text-small text-danger">
              <CircleAlertIcon className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
              {t("crash.openLogFailed")}
            </p>
          )}
        </DialogBody>
        <DialogFooter>
          {logFile && <Button onClick={openLog}>{t("crash.openLog")}</Button>}
          {canSave ? (
            <Button
              variant="primary"
              aria-disabled={saving || undefined}
              onClick={() => void save()}
            >
              {saving && <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />}
              {saving ? t("crash.saving") : t("crash.save")}
            </Button>
          ) : (
            !logFile && <Button onClick={() => setOpen(false)}>{t("common.close")}</Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function ReportView({ report }: { report: CrashReportDto }) {
  const { t, i18n } = useTranslation();
  const sourcesId = useId();
  if (report.sources.length === 0) {
    return (
      <div className="flex flex-col gap-1">
        <h3 className="text-body font-semibold">{t("crash.empty.title")}</h3>
        <p className="text-small text-muted-foreground">{t("crash.empty.body")}</p>
      </div>
    );
  }
  const now = Date.now();
  return (
    <>
      {report.findings.length === 0 ? (
        <div className="flex flex-col gap-1">
          <h3 className="text-body font-semibold">{t("crash.none.title")}</h3>
          <p className="text-small text-muted-foreground">{t("crash.none.body")}</p>
        </div>
      ) : (
        <ul aria-label={t("crash.findings")} className="flex flex-col gap-4">
          {report.findings.map((f) => (
            <FindingView key={f.cause.kind} finding={f} />
          ))}
        </ul>
      )}
      <div className="flex flex-col gap-1">
        <h3 id={sourcesId} className="text-small font-semibold">
          {t("crash.sources")}
        </h3>
        <ul
          aria-labelledby={sourcesId}
          className="flex flex-col text-small text-muted-foreground tabular-nums"
        >
          {report.sources.map((s) => {
            const time = sourceTime(s.modified, i18n.language, now);
            return (
              <li key={s.kind} className="[overflow-wrap:anywhere]">
                {time ? t("crash.source", { name: s.name, time }) : s.name}
              </li>
            );
          })}
        </ul>
      </div>
    </>
  );
}

function FindingView({ finding }: { finding: CrashFindingDto }) {
  const { t, i18n } = useTranslation();
  const { cause, evidence } = finding;
  const { title, body } = causeCopy(cause, i18n.language, t);
  return (
    <li className="flex flex-col gap-2">
      <div className="flex flex-col gap-1">
        <h3 className="text-body font-semibold">{title}</h3>
        <p className="text-small text-muted-foreground [overflow-wrap:anywhere]">{body}</p>
        {cause.kind === "unknown" && cause.description && (
          <p className="text-small text-muted-foreground [overflow-wrap:anywhere]">
            {t("crash.description", { description: isolate(cause.description) })}
          </p>
        )}
      </div>
      {evidence && (
        <div
          role="region"
          aria-label={t("crash.evidence")}
          tabIndex={0}
          className="max-h-40 w-full overflow-auto rounded-md bg-background p-3 font-mono text-mono whitespace-pre-wrap text-muted-foreground [font-variant-ligatures:none] [overflow-wrap:anywhere]"
        >
          {evidence}
        </div>
      )}
    </li>
  );
}
