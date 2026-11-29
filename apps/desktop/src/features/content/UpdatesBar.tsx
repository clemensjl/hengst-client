import { LoaderCircleIcon, RefreshCwIcon } from "lucide-react";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import { describeError } from "@/features/errors/errorCopy";
import { isolate } from "@/lib/bidi";
import { useContent, type Running } from "./contentStore";
import { LOCK_REASON_ID, type Lock } from "./format";

/** DESIGN.md 11.15: one phase line (announced) and the batch size (not announced), with Cancel. */
export function OperationProgress({
  running,
  onCancel,
}: {
  running: Running;
  onCancel?: () => void;
}) {
  const { t } = useTranslation();
  // The live region mounts empty and gets its first phase right after (a region that mounts
  // together with its text is not announced).
  const [shown, setShown] = useState(false);
  useEffect(() => setShown(true), []);
  return (
    <div data-slot="content-progress" className="flex flex-col gap-1">
      <div className="flex flex-wrap items-center gap-4">
        <div className="flex min-w-0 flex-col">
          <p aria-live="polite" className="min-h-6 text-body">
            {shown ? t(`content.progress.${running.phase}`) : null}
          </p>
          <p className="h-5 text-small text-muted-foreground tabular-nums">
            {running.count !== null ? t("content.progress.files", { count: running.count }) : ""}
          </p>
        </div>
        {onCancel && (
          <Button
            aria-disabled={running.op === null || running.cancelRefused || undefined}
            onClick={() => {
              if (running.op !== null && !running.cancelRefused) onCancel();
            }}
          >
            {t("common.cancel")}
          </Button>
        )}
      </div>
      {running.cancelRefused && (
        <p className="text-small text-muted-foreground">{t("content.progress.cancelRefused")}</p>
      )}
    </div>
  );
}

/**
 * DESIGN.md 11.15: "Check for updates", then "Update all (n)" as the screen's primary action, the
 * progress of a run, and its result.
 */
export function UpdatesBar({ lock, hasItems }: { lock: Lock | null; hasItems: boolean }) {
  const { t } = useTranslation();
  const updates = useContent((s) => s.updates);
  const updating = useContent((s) => s.updating);
  const result = useContent((s) => s.updateResult);
  const check = useContent((s) => s.checkUpdates);
  const apply = useContent((s) => s.applyUpdates);
  const cancel = useContent((s) => s.cancelUpdates);
  const dismiss = useContent((s) => s.dismissUpdateResult);
  const checking = updates.status === "checking";
  const n = updates.candidates.length;
  const inert = lock !== null || checking || updating !== null;
  const status =
    updates.status === "ready"
      ? n > 0
        ? t("content.updates.found", { count: n })
        : t("content.updates.none")
      : "";

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        {hasItems && (
          <Button
            data-slot="updates-check"
            aria-disabled={inert || undefined}
            aria-describedby={lock ? LOCK_REASON_ID : undefined}
            onClick={() => !inert && void check()}
          >
            {checking ? (
              <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />
            ) : (
              <RefreshCwIcon aria-hidden="true" />
            )}
            {checking ? t("content.updates.checking") : t("content.updates.check")}
          </Button>
        )}
        {updates.status === "ready" && n > 0 && !updating && (
          <Button
            variant="primary"
            aria-disabled={lock !== null || undefined}
            aria-describedby={lock ? LOCK_REASON_ID : undefined}
            onClick={() => lock === null && void apply()}
          >
            {t("content.updates.applyAll", { count: n })}
          </Button>
        )}
        {/* In the page before its text, so the first result is announced too. */}
        <p role="status" className="text-small text-muted-foreground">
          {status}
        </p>
      </div>
      {updates.status === "error" && updates.error && (
        <ErrorPanel error={updates.error} onRetry={check} />
      )}
      {updating && <OperationProgress running={updating} onCancel={() => void cancel()} />}
      {result && result.failed.length > 0 && (
        <div role="alert" className="flex flex-col gap-2 rounded-lg border bg-surface-raised p-4">
          <p className="text-body font-semibold">{t("content.updates.failed")}</p>
          <ul className="flex flex-col gap-1">
            {result.failed.map((f) => (
              <li
                key={f.file}
                className="text-small text-muted-foreground [overflow-wrap:anywhere]"
              >
                {isolate(f.file)}: {describeError(f.error, t).title}
              </li>
            ))}
          </ul>
          <div>
            <Button variant="ghost" onClick={dismiss}>
              {t("common.close")}
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
