import { CircleAlertIcon, LoaderCircleIcon } from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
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
import type { CompanionPlanDto } from "@/ipc/bindings/CompanionPlanDto";
import type { CompanionStatusDto } from "@/ipc/bindings/CompanionStatusDto";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { contentListeners } from "@/ipc/events";
import { isolate } from "@/lib/bidi";
import type { Running } from "./contentStore";
import { LOCK_REASON_ID, type Lock } from "./format";
import { PlanFiles } from "./ProfilePlanView";
import { runPlans } from "./profileStore";
import { OperationProgress } from "./UpdatesBar";

type Load =
  { status: "loading" } | { status: "ready"; data: CompanionStatusDto } | { status: "error" };

/**
 * DESIGN.md 11.13: under the profile line, "Hengst mod: not installed" with "Add Hengst mod…",
 * only while the mod is available for the instance and not installed. Nothing is added without
 * that click; every other state shows in the list or nowhere.
 */
export function CompanionBar({ instance, lock }: { instance: InstanceDto; lock: Lock | null }) {
  const { t } = useTranslation();
  const [load, setLoad] = useState<Load>({ status: "loading" });
  const [open, setOpen] = useState(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const read = useCallback(async () => {
    // A reread keeps the line until the answer is there.
    setLoad((l) => (l.status === "ready" ? l : { status: "loading" }));
    try {
      const data = await api.companionStatus(instance.id);
      if (mounted.current) setLoad({ status: "ready", data });
    } catch {
      if (mounted.current) setLoad({ status: "error" });
    }
  }, [instance.id]);
  useEffect(() => {
    void read();
  }, [read]);
  // Installs, removals and switches from anywhere change the state.
  useEffect(() => {
    const reread = () => void read();
    contentListeners.add(reread);
    return () => {
      contentListeners.delete(reread);
    };
  }, [read]);

  // Nothing while reading: most instances show no line, a placeholder would collapse again.
  if (load.status === "loading") return null;
  if (load.status === "error")
    return (
      <div className="flex flex-wrap items-center gap-x-4">
        <p role="alert" className="flex items-center gap-2 text-small text-danger">
          <CircleAlertIcon className="size-4 shrink-0" aria-hidden="true" />
          {t("companion.loadFailed")}
        </p>
        <Button variant="link" onClick={() => void read()}>
          {t("common.retry")}
        </Button>
      </div>
    );
  // The dialog stays while it installs, even when the state moves on under it.
  if (load.data.kind !== "available" && !open) return null;

  return (
    <div data-slot="companion-bar" className="flex flex-wrap items-center gap-4">
      {load.data.kind === "available" && (
        <>
          <p className="text-body">{t("companion.line")}</p>
          <Button
            aria-disabled={lock ? true : undefined}
            aria-describedby={lock ? LOCK_REASON_ID : undefined}
            onClick={() => !lock && setOpen(true)}
          >
            {t("companion.add")}
          </Button>
        </>
      )}
      {open && (
        <CompanionDialog
          instance={instance}
          lock={lock}
          onInstalled={() => {
            toast(t("companion.installed"));
            void read();
          }}
          onClosed={() => setOpen(false)}
        />
      )}
    </div>
  );
}

type PlanLoad =
  | { status: "loading" }
  | { status: "ready"; plan: CompanionPlanDto }
  | { status: "error"; error: ErrorDto };

/**
 * DESIGN.md 11.13 "Add the Hengst mod to {{name}}": the plan (files as in 11.14), installed plan by
 * plan on "Install" with the progress of 11.15. A failure keeps the dialog and plans again.
 */
function CompanionDialog({
  instance,
  lock,
  onInstalled,
  onClosed,
}: {
  instance: InstanceDto;
  lock: Lock | null;
  onInstalled: () => void;
  onClosed: () => void;
}) {
  const { t } = useTranslation();
  const ids = { planning: useId(), failed: useId() };
  const [open, setOpen] = useState(true);
  const [load, setLoad] = useState<PlanLoad>({ status: "loading" });
  const [running, setRunning] = useState<Running | null>(null);
  const [failure, setFailure] = useState<ErrorDto | "cancelled" | null>(null);
  const installing = useRef(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const resolve = useCallback(async () => {
    setLoad({ status: "loading" });
    try {
      const plan = await api.companionPlan(instance.id);
      if (mounted.current) setLoad({ status: "ready", plan });
    } catch (e) {
      if (mounted.current) setLoad({ status: "error", error: errorOf(e) });
    }
  }, [instance.id]);
  useEffect(() => {
    void resolve();
  }, [resolve]);

  const plan = load.status === "ready" ? load.plan : null;
  const inert = lock !== null || !plan || running !== null;

  const install = async () => {
    // Before the first await: a double click installs once.
    if (inert || installing.current || !plan) return;
    installing.current = true;
    setFailure(null);
    try {
      const outcome = await runPlans(
        plan.plans.map((p) => p.planId),
        (r) => mounted.current && setRunning(r),
      );
      if (!mounted.current) return;
      setRunning(null);
      if (outcome.kind === "done") {
        onInstalled();
        setOpen(false);
      } else {
        setFailure(outcome.kind === "failed" ? outcome.error : "cancelled");
        // The plans are used up once the install started.
        void resolve();
      }
    } finally {
      installing.current = false;
    }
  };

  const cancel = () => {
    if (running?.op != null && !running.cancelRefused)
      api.contentCancel(running.op).then(
        (stopped) =>
          !stopped && mounted.current && setRunning((r) => r && { ...r, cancelRefused: true }),
        () => {},
      );
  };

  const reasonId = lock
    ? LOCK_REASON_ID
    : load.status === "loading"
      ? ids.planning
      : failure
        ? ids.failed
        : undefined;

  return (
    <Dialog
      open={open}
      onOpenChange={(next, details) => {
        // While files are being installed the dialog stays; Cancel stops the install.
        if (!next && (running || details.reason === "outside-press")) details.cancel();
        else if (!next) setOpen(false);
      }}
      onOpenChangeComplete={(isOpen) => !isOpen && onClosed()}
    >
      <DialogContent
        className="w-140"
        closeLabel={t("common.close")}
        closeBusyReason={running ? t("content.plan.closeBusy") : undefined}
        finalFocus={() =>
          document.querySelector<HTMLElement>('[data-slot="updates-check"]') ?? true
        }
      >
        <DialogTitle>{t("companion.addTitle", { name: isolate(instance.name) })}</DialogTitle>
        <DialogBody className="flex flex-col gap-4">
          {failure && (
            <div className="flex flex-col gap-2">
              <p
                id={ids.failed}
                role="alert"
                className="flex items-center gap-2 text-small text-danger"
              >
                <CircleAlertIcon className="size-4 shrink-0" aria-hidden="true" />
                {t("companion.notInstalled")}
              </p>
              {failure === "cancelled" ? (
                <p className="text-small text-muted-foreground">{t("profile.cancelled")}</p>
              ) : (
                <ErrorPanel error={failure} />
              )}
            </div>
          )}
          {load.status === "loading" && (
            <div aria-busy="true" className="flex flex-col gap-2">
              <p id={ids.planning} className="text-small text-muted-foreground">
                {t("content.plan.loading")}
              </p>
              <Skeleton className="h-12 w-full" />
            </div>
          )}
          {load.status === "error" && (
            <ErrorPanel error={load.error} onRetry={() => void resolve()} />
          )}
          {plan && <PlanFiles plans={plan.plans} />}
          {running && <OperationProgress running={running} />}
        </DialogBody>
        <DialogFooter>
          <Button
            aria-disabled={
              (running !== null && (running.op === null || running.cancelRefused)) || undefined
            }
            onClick={() => (running ? cancel() : setOpen(false))}
          >
            {t("common.cancel")}
          </Button>
          <Button
            variant="primary"
            aria-disabled={inert || undefined}
            aria-describedby={reasonId}
            onClick={() => void install()}
          >
            {running ? <LoaderCircleIcon className="spinner size-4" aria-hidden="true" /> : null}
            {running ? t("content.plan.installing") : t("content.plan.install")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
