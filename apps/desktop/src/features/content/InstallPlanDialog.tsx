import { CircleAlertIcon, ExternalLinkIcon, LoaderCircleIcon } from "lucide-react";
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
import {
  Select,
  SelectContent,
  SelectItem,
  SelectItemText,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import type { ContentVersionDto } from "@/ipc/bindings/ContentVersionDto";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstallPlanDto } from "@/ipc/bindings/InstallPlanDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { ProjectHitDto } from "@/ipc/bindings/ProjectHitDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate, stripBidi } from "@/lib/bidi";
import { advance, RUNNING, useContent, type Platform, type Running } from "./contentStore";
import { formatBytes, LOCK_REASON_ID, type Lock } from "./format";
import { OperationProgress } from "./UpdatesBar";

type Load<T> =
  { status: "loading" } | { status: "ready"; data: T } | { status: "error"; error: ErrorDto };

/**
 * DESIGN.md 11.14: the version to install, every file it brings (dependencies included) with
 * their sizes, then the install with progress and Cancel. Nothing is downloaded before the click.
 */
export function InstallPlanDialog({
  instance,
  hit,
  lock,
  returnTo,
  onClosed,
}: {
  instance: InstanceDto;
  hit: ProjectHitDto;
  lock: Lock | null;
  returnTo: HTMLElement;
  onClosed: () => void;
}) {
  const { t, i18n } = useTranslation();
  const ids = { version: useId(), blocked: useId() };
  const provider = hit.provider as Platform;
  const [open, setOpen] = useState(true);
  const [versions, setVersions] = useState<Load<ContentVersionDto[]>>({ status: "loading" });
  const [chosen, setChosen] = useState<string | null>(null);
  const [plan, setPlan] = useState<Load<InstallPlanDto> | null>(null);
  const [running, setRunning] = useState<Running | null>(null);
  const [failure, setFailure] = useState<ErrorDto | null>(null);
  const [openFailed, setOpenFailed] = useState(false);
  const starting = useRef(false);
  const cancelling = useRef(false);
  const mounted = useRef(true);
  useEffect(
    () => () => {
      mounted.current = false;
    },
    [],
  );
  const name = isolate(hit.title);

  const loadVersions = useCallback(async () => {
    setVersions({ status: "loading" });
    try {
      const data = await api.contentVersions(instance.id, provider, hit.id);
      if (!mounted.current) return;
      setVersions({ status: "ready", data });
      setChosen(data[0]?.id ?? null);
    } catch (e) {
      if (mounted.current) setVersions({ status: "error", error: errorOf(e) });
    }
  }, [instance.id, provider, hit.id]);
  useEffect(() => {
    void loadVersions();
  }, [loadVersions]);

  const version =
    versions.status === "ready" ? (versions.data.find((v) => v.id === chosen) ?? null) : null;

  // The newest request wins: a plan for a version chosen before is dropped.
  const planFor = useRef<string | null>(null);
  const loadPlan = useCallback(
    async (v: ContentVersionDto) => {
      planFor.current = v.id;
      setPlan({ status: "loading" });
      try {
        const data = await api.contentPlanInstall(instance.id, provider, v.id);
        if (mounted.current && planFor.current === v.id) setPlan({ status: "ready", data });
      } catch (e) {
        if (mounted.current && planFor.current === v.id)
          setPlan({ status: "error", error: errorOf(e) });
      }
    },
    [instance.id, provider],
  );
  useEffect(() => {
    // Another version: the failure of the last one no longer applies.
    setFailure(null);
    if (version && !version.blocked) void loadPlan(version);
    else {
      planFor.current = null;
      setPlan(null);
    }
  }, [version, loadPlan]);

  const ready = plan?.status === "ready" ? plan.data : null;
  const blocked = version?.blocked ?? false;
  const reasonId = lock ? LOCK_REASON_ID : blocked ? ids.blocked : undefined;
  const inert = lock !== null || !ready || running !== null || blocked;

  const install = async () => {
    // Before the first await: a double click installs once.
    if (inert || starting.current || !ready) return;
    starting.current = true;
    setFailure(null);
    setRunning(RUNNING);
    const replan = () => version && void loadPlan(version);
    try {
      await api.contentInstall(ready.planId, (e) => {
        if (!mounted.current) return;
        if (e.event === "installed") {
          toast(t("content.plan.done", { name }));
          if (useContent.getState().installed.status !== "idle")
            void useContent.getState().loadInstalled();
          setOpen(false);
        } else if (e.event === "failed") {
          setRunning(null);
          setFailure(e.data.error);
          // The plan is used up once the install started.
          replan();
        } else if (e.event === "cancelled") {
          setRunning(null);
          replan();
        } else {
          setRunning((r) => r && advance(r, e));
        }
      });
    } catch (e) {
      // Refused before it started (busy, the game runs): the plan is still there.
      if (mounted.current) {
        setRunning(null);
        setFailure(errorOf(e));
      }
    } finally {
      starting.current = false;
    }
  };

  const cancel = async () => {
    const op = running?.op;
    if (cancelling.current || op === null || op === undefined || running?.cancelRefused) return;
    cancelling.current = true;
    try {
      if (!(await api.contentCancel(op)) && mounted.current)
        setRunning((r) => r && { ...r, cancelRefused: true });
    } catch (e) {
      if (mounted.current) setFailure(errorOf(e));
    } finally {
      cancelling.current = false;
    }
  };

  const openPage = () => {
    setOpenFailed(false);
    // Only the provider and the slug travel; Rust builds and checks the address.
    api
      .openUrl({ projectPage: { provider: hit.provider, slug: hit.slug } })
      .catch(() => mounted.current && setOpenFailed(true));
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next, details) => {
        // While files are being installed the dialog stays; Cancel stops the install.
        if (!next && running) details.cancel();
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
        <DialogTitle>{t("content.plan.title", { name })}</DialogTitle>
        <DialogBody className="flex flex-col gap-4">
          {versions.status === "error" ? (
            <ErrorPanel error={versions.error} onRetry={loadVersions} />
          ) : (
            <div className="flex flex-col gap-2">
              <span id={ids.version} className="text-label">
                {t("content.plan.version")}
              </span>
              {versions.status === "loading" ? (
                <Select key="loading" disabled>
                  <SelectTrigger aria-labelledby={ids.version}>
                    {t("content.plan.loadingVersions")}
                  </SelectTrigger>
                </Select>
              ) : versions.data.length === 0 ? (
                <p className="text-small text-muted-foreground">{t("content.plan.noVersions")}</p>
              ) : (
                <Select<string>
                  // Its own instance: the loading select above is uncontrolled.
                  key="ready"
                  items={versions.data.map((v) => ({ value: v.id, label: stripBidi(v.name) }))}
                  value={chosen}
                  disabled={running !== null}
                  onValueChange={(v) => v && setChosen(v)}
                >
                  <SelectTrigger aria-labelledby={ids.version}>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {versions.data.map((v) => (
                      <SelectItem key={v.id} value={v.id}>
                        <SelectItemText className="min-w-0 truncate">
                          <bdi>{stripBidi(v.name)}</bdi>
                        </SelectItemText>
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              )}
            </div>
          )}
          {blocked && (
            <div className="flex flex-col items-start gap-2">
              <p id={ids.blocked} className="text-body">
                {t("content.blocked.text")}
              </p>
              <Button
                aria-label={t("common.opensInBrowser", { name: t("content.blocked.open") })}
                onClick={openPage}
              >
                {t("content.blocked.open")}
                <ExternalLinkIcon aria-hidden="true" />
              </Button>
              {openFailed && (
                <p role="alert" className="flex items-center gap-2 text-small text-danger">
                  <CircleAlertIcon className="size-4 shrink-0" aria-hidden="true" />
                  {t("content.openFailed")}
                </p>
              )}
            </div>
          )}
          {plan?.status === "loading" && (
            <div aria-busy="true" className="flex flex-col gap-2">
              <p className="text-small text-muted-foreground">{t("content.plan.loading")}</p>
              <Skeleton className="h-12 w-full" />
            </div>
          )}
          {plan?.status === "error" && (
            <ErrorPanel
              error={plan.error}
              onRetry={version ? () => loadPlan(version) : undefined}
            />
          )}
          {ready && (
            <div className="flex flex-col gap-2">
              <h3 className="text-body font-semibold">{t("content.plan.files")}</h3>
              <ul className="flex flex-col">
                {ready.files.map((f) => (
                  <li
                    key={`${f.projectId}/${f.versionId}`}
                    className="grid grid-cols-[minmax(0,1fr)_auto] gap-4 border-b py-2 last:border-b-0"
                  >
                    <span className="flex min-w-0 flex-col">
                      <bdi className="text-body [overflow-wrap:anywhere]">{stripBidi(f.title)}</bdi>
                      <span className="flex flex-wrap gap-x-4 text-caption text-muted-foreground">
                        {!f.explicit && <span>{t("content.plan.dependency")}</span>}
                        <bdi className="[overflow-wrap:anywhere]">{stripBidi(f.versionName)}</bdi>
                        <bdi className="[overflow-wrap:anywhere]">{stripBidi(f.fileName)}</bdi>
                      </span>
                    </span>
                    <span className="text-small text-muted-foreground tabular-nums">
                      {formatBytes(f.size, i18n.language)}
                    </span>
                  </li>
                ))}
              </ul>
              <p className="text-small tabular-nums">
                {t("content.plan.total", {
                  count: ready.files.length,
                  size: formatBytes(ready.totalBytes, i18n.language),
                })}
              </p>
            </div>
          )}
          {running && <OperationProgress running={running} />}
          {failure && <ErrorPanel error={failure} autoFocus />}
        </DialogBody>
        <DialogFooter>
          <Button
            aria-disabled={
              (running !== null && (running.op === null || running.cancelRefused)) || undefined
            }
            onClick={() => (running ? void cancel() : setOpen(false))}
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
