import { CircleAlertIcon, LoaderCircleIcon } from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Segments } from "@/components/Segments";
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
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { ProfileIdDto } from "@/ipc/bindings/ProfileIdDto";
import type { ProfilePlanDto } from "@/ipc/bindings/ProfilePlanDto";
import type { ProfilesDto } from "@/ipc/bindings/ProfilesDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate } from "@/lib/bidi";
import { useContent, type Running } from "./contentStore";
import { LOCK_REASON_ID, type Lock } from "./format";
import { ProfilePlanView } from "./ProfilePlanView";
import { runProfile } from "./profileStore";
import { OperationProgress } from "./UpdatesBar";

type Load =
  | { status: "loading" }
  | { status: "ready"; plan: ProfilePlanDto }
  | { status: "error"; error: ErrorDto };

/**
 * DESIGN.md 11.17 "Apply profile": the profiles the instance can take, the plan of the chosen one
 * (files as in 11.14, then the notes), "Install profile". A profile with nothing to add only applies
 * and says that mods of an earlier profile stay. Width 560.
 */
export function ApplyProfileDialog({
  instance,
  profiles,
  lock,
  returnTo,
  onApplied,
  onClosed,
}: {
  instance: InstanceDto;
  profiles: ProfilesDto;
  lock: Lock | null;
  returnTo: HTMLElement;
  onApplied: () => void;
  onClosed: () => void;
}) {
  const { t } = useTranslation();
  const ids = { label: useId(), failed: useId(), planning: useId() };
  const [open, setOpen] = useState(true);
  const first: ProfileIdDto =
    profiles.current && profiles.available.includes(profiles.current.id)
      ? profiles.current.id
      : profiles.available.includes("maxFps")
        ? "maxFps"
        : profiles.available[0];
  const [chosen, setChosen] = useState<ProfileIdDto>(first);
  const [load, setLoad] = useState<Load>({ status: "loading" });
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

  // The newest request wins: a plan for a profile chosen before is dropped.
  const planFor = useRef<ProfileIdDto | null>(null);
  const resolve = useCallback(
    async (profile: ProfileIdDto) => {
      planFor.current = profile;
      setLoad({ status: "loading" });
      try {
        const plan = await api.profilePlan(instance.id, profile);
        if (mounted.current && planFor.current === profile) setLoad({ status: "ready", plan });
      } catch (e) {
        if (mounted.current && planFor.current === profile)
          setLoad({ status: "error", error: errorOf(e) });
      }
    },
    [instance.id],
  );
  useEffect(() => {
    void resolve(chosen);
  }, [resolve, chosen]);

  const plan = load.status === "ready" ? load.plan : null;
  const inert = lock !== null || !plan || running !== null;
  const empty = plan !== null && plan.plans.length === 0;

  const install = async () => {
    // Before the first await: a double click installs once.
    if (inert || installing.current || !plan) return;
    installing.current = true;
    setFailure(null);
    try {
      const outcome = await runProfile(plan, (r) => mounted.current && setRunning(r));
      if (!mounted.current) return;
      if (outcome.kind === "done") {
        toast(
          t("profile.applied", {
            profile: t(`profile.${plan.profile}`),
            name: isolate(instance.name),
          }),
        );
        if (useContent.getState().installed.status !== "idle")
          void useContent.getState().loadInstalled();
        onApplied();
        setOpen(false);
      } else {
        setFailure(outcome.kind === "failed" ? outcome.error : "cancelled");
        // The plan is used up once the install started.
        void resolve(chosen);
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
    : failure
      ? ids.failed
      : load.status === "loading"
        ? ids.planning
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
        finalFocus={() => returnTo}
      >
        <DialogTitle>{t("profile.applyTitle", { name: isolate(instance.name) })}</DialogTitle>
        <DialogBody className="flex flex-col gap-4">
          <div className="flex flex-col gap-2">
            <span id={ids.label} className="text-label">
              {t("profile.label")}
            </span>
            <Segments
              value={chosen}
              options={profiles.available.map((p) => ({ value: p, label: t(`profile.${p}`) }))}
              onChange={(p) => {
                setFailure(null);
                setChosen(p);
              }}
              labelledBy={ids.label}
              disabled={running !== null}
              className="flex flex-wrap gap-2"
            />
          </div>
          {failure && (
            <div className="flex flex-col gap-2">
              <p
                id={ids.failed}
                role="alert"
                className="flex items-center gap-2 text-small text-danger"
              >
                <CircleAlertIcon className="size-4 shrink-0" aria-hidden="true" />
                {t("profile.notApplied")}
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
                {t("profile.planning")}
              </p>
              <Skeleton className="h-12 w-full" />
            </div>
          )}
          {load.status === "error" && (
            <ErrorPanel error={load.error} onRetry={() => void resolve(chosen)} />
          )}
          {plan && (
            <ProfilePlanView
              plan={plan}
              game={instance.game}
              emptyText={t("profile.nothingToInstall")}
            />
          )}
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
            {running
              ? t("profile.installing")
              : empty
                ? t("profile.applyEmpty")
                : t("profile.install")}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
