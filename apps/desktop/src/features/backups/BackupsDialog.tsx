import { CircleAlertIcon, InfoIcon, LoaderCircleIcon, TriangleAlertIcon } from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Badge } from "@/components/Badge";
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
import { formatBytes, useLock } from "@/features/content/format";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import type { BackupDto } from "@/ipc/bindings/BackupDto";
import type { BackupEvent } from "@/ipc/bindings/BackupEvent";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { RestoredDto } from "@/ipc/bindings/RestoredDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate } from "@/lib/bidi";
import { BackupConfirm, type Confirming } from "./BackupConfirm";

type List =
  | { status: "loading"; data: BackupDto[] | null }
  | { status: "ready"; data: BackupDto[] }
  | { status: "error"; data: BackupDto[] | null; error: ErrorDto };

/** What the last backup or restore left to say in the dialog. */
type Notice =
  | { kind: "error"; error: ErrorDto }
  | { kind: "cancelled" }
  | { kind: "skipped"; count: number }
  | { kind: "restored"; restored: RestoredDto };

/** Date and time of a backup in the UI language (DESIGN.md 3.3). */
export function backupDate(backup: BackupDto, lang: string): string {
  return new Intl.DateTimeFormat(lang, { dateStyle: "medium", timeStyle: "short" }).format(
    new Date(backup.createdAt * 1000),
  );
}

/**
 * DESIGN.md 11.19 "Backups": the instance's backups newest first, "Back up now" as the one primary
 * action, restore and delete per row behind a confirmation. Width 560. No file from outside can be
 * chosen here: a backup is one of the instance's own files, named by the list.
 */
export function BackupsDialog({
  instance,
  returnTo,
  onClosed,
}: {
  instance: InstanceDto;
  returnTo: HTMLElement | null;
  onClosed: () => void;
}) {
  const { t, i18n } = useTranslation();
  const reasonId = useId();
  const [open, setOpen] = useState(true);
  const [list, setList] = useState<List>({ status: "loading", data: null });
  const [creating, setCreating] = useState<{ op: number | null } | null>(null);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [confirming, setConfirming] = useState<Confirming | null>(null);
  const starting = useRef(false);
  const primary = useRef<HTMLButtonElement>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const lock = useLock(instance.id);
  const name = isolate(instance.name);
  const reason =
    lock === "running"
      ? t("backups.locked.running", { name })
      : lock === "quitting"
        ? t("content.locked.quitting")
        : null;

  const load = useCallback(async () => {
    setList((l) => ({ status: "loading", data: l.data }));
    try {
      const data = await api.backupsList(instance.id);
      if (mounted.current) setList({ status: "ready", data });
    } catch (e) {
      if (mounted.current) setList((l) => ({ status: "error", data: l.data, error: errorOf(e) }));
    }
  }, [instance.id]);
  useEffect(() => {
    void load();
  }, [load]);

  const onEvent = (e: BackupEvent) => {
    if (!mounted.current) return;
    switch (e.event) {
      case "started":
        setCreating((c) => c && { op: e.data.op });
        return;
      case "created":
        setCreating(null);
        if (e.data.skipped > 0) setNotice({ kind: "skipped", count: e.data.skipped });
        toast(t("backups.created"));
        void load();
        return;
      case "failed":
        setCreating(null);
        setNotice({ kind: "error", error: e.data.error });
        return;
      case "cancelled":
        setCreating(null);
        setNotice({ kind: "cancelled" });
        return;
    }
  };

  const create = async () => {
    // Before the first await: a double click backs up once.
    if (reason || creating || starting.current) return;
    starting.current = true;
    setNotice(null);
    setCreating({ op: null });
    try {
      await api.backupCreate(instance.id, onEvent);
    } catch (e) {
      if (mounted.current) {
        setCreating(null);
        setNotice({ kind: "error", error: errorOf(e) });
      }
    } finally {
      starting.current = false;
    }
  };

  const cancel = () => {
    if (creating?.op != null) api.backupCancel(creating.op).catch(() => {});
  };

  const ask = (kind: "restore" | "delete", backup: BackupDto, from: HTMLElement) => {
    if (creating || (kind === "restore" && reason)) return;
    setConfirming({ kind, step: "confirm", backup, from });
  };

  const restored = (r: RestoredDto, backup: BackupDto) => {
    toast(t("backups.restored", { date: backupDate(backup, i18n.language) }));
    setNotice(r.previousKept || r.reset.length > 0 ? { kind: "restored", restored: r } : null);
    void load();
  };

  const busy = creating !== null;
  const data = list.data;

  return (
    <Dialog
      open={open}
      onOpenChange={(next, details) => {
        // While it backs up the dialog stays; "Cancel" is the way out.
        if (!next && busy) details.cancel();
        else if (!next) setOpen(false);
      }}
      onOpenChangeComplete={(isOpen) => !isOpen && onClosed()}
    >
      <DialogContent
        className="w-140"
        closeLabel={t("common.close")}
        closeBusyReason={busy ? t("backups.closeBusy") : undefined}
        finalFocus={() => returnTo ?? true}
      >
        <DialogTitle>{t("backups.title", { name })}</DialogTitle>
        <DialogBody className="flex flex-col gap-4">
          {reason && (
            <p id={reasonId} className="flex items-start gap-2 text-small text-muted-foreground">
              <InfoIcon className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
              {reason}
            </p>
          )}
          {creating && <BackupProgress op={creating.op} onCancel={cancel} />}
          {notice && <NoticeView notice={notice} />}
          {list.status === "error" && <ErrorPanel error={list.error} onRetry={load} />}
          {data === null ? (
            list.status === "loading" && (
              <Delayed>
                <ul className="flex flex-col" aria-hidden="true">
                  {[0, 1, 2].map((i) => (
                    <li key={i} data-slot="skeleton-row" className="flex h-16 items-center">
                      <Skeleton className="h-4 w-48" />
                    </li>
                  ))}
                </ul>
              </Delayed>
            )
          ) : data.length === 0 ? (
            <div className="flex flex-col gap-1">
              <h3 className="text-body font-semibold">{t("backups.empty.title")}</h3>
              <p className="text-small text-muted-foreground">{t("backups.empty.body")}</p>
            </div>
          ) : (
            <ul aria-label={t("backups.list")} className="flex flex-col">
              {data.map((b) => {
                const date = backupDate(b, i18n.language);
                return (
                  <li
                    key={b.name}
                    className="flex min-h-16 flex-wrap items-center gap-4 border-t border-border py-3 first:border-t-0"
                  >
                    <div className="flex min-w-0 flex-1 flex-col gap-1">
                      <span className="text-body tabular-nums">{date}</span>
                      <span className="flex flex-wrap items-center gap-3 text-small text-muted-foreground tabular-nums">
                        <span>{formatBytes(b.size, i18n.language)}</span>
                        <span>{t("backups.files", { count: b.files })}</span>
                        {b.otherInstance && <Badge>{t("backups.otherInstance")}</Badge>}
                      </span>
                    </div>
                    <div className="flex gap-2">
                      <Button
                        aria-label={t("backups.restoreFrom", { date })}
                        aria-disabled={reason || busy ? true : undefined}
                        aria-describedby={reason ? reasonId : undefined}
                        onClick={(e) => ask("restore", b, e.currentTarget)}
                      >
                        {t("backups.restore")}
                      </Button>
                      <Button
                        variant="ghost"
                        aria-label={t("backups.deleteFrom", { date })}
                        aria-disabled={busy || undefined}
                        onClick={(e) => ask("delete", b, e.currentTarget)}
                      >
                        {t("backups.delete")}
                      </Button>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </DialogBody>
        <DialogFooter>
          <Button aria-disabled={busy || undefined} onClick={() => !busy && setOpen(false)}>
            {t("common.close")}
          </Button>
          <Button
            ref={primary}
            variant="primary"
            aria-disabled={reason || busy ? true : undefined}
            aria-describedby={reason ? reasonId : undefined}
            onClick={() => void create()}
          >
            {busy && <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />}
            {busy ? t("backups.creating") : t("backups.create")}
          </Button>
        </DialogFooter>
        {confirming && (
          <BackupConfirm
            key={`${confirming.kind}-${confirming.backup.name}`}
            instance={instance}
            confirming={confirming}
            date={backupDate(confirming.backup, i18n.language)}
            fallbackFocus={primary}
            onStep={setConfirming}
            onRestored={restored}
            onDeleted={() => {
              toast(t("backups.deleted"));
              return load();
            }}
            onGone={load}
            onClosed={() => setConfirming(null)}
          />
        )}
      </DialogContent>
    </Dialog>
  );
}

/** DESIGN.md 11.15: the phase as a live region (the core reports no share, so no bar) and Cancel. */
function BackupProgress({ op, onCancel }: { op: number | null; onCancel: () => void }) {
  const { t } = useTranslation();
  // The live region mounts empty and gets its text right after (one that mounts with its text is
  // not announced).
  const [shown, setShown] = useState(false);
  useEffect(() => setShown(true), []);
  return (
    <div className="flex flex-wrap items-center gap-4">
      <p aria-live="polite" className="min-h-6 min-w-0 flex-1 text-body">
        {shown ? t("backups.progress") : null}
      </p>
      <Button aria-disabled={op === null || undefined} onClick={() => op !== null && onCancel()}>
        {t("common.cancel")}
      </Button>
    </div>
  );
}

function NoticeView({ notice }: { notice: Notice }) {
  const { t } = useTranslation();
  const [openError, setOpenError] = useState<ErrorDto | null>(null);
  switch (notice.kind) {
    case "error":
      return <ErrorPanel error={notice.error} autoFocus />;
    case "cancelled":
      return (
        <p role="status" className="text-small text-muted-foreground">
          {t("backups.cancelled")}
        </p>
      );
    case "skipped":
      return (
        <p className="flex items-start gap-2 text-small text-muted-foreground">
          <InfoIcon className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
          {t("backups.skipped", { count: notice.count })}
        </p>
      );
    case "restored": {
      const { previousKept, reset } = notice.restored;
      return (
        <div className="flex flex-col gap-2">
          {reset.map((r) => (
            <p key={r} className="flex items-start gap-2 text-small text-muted-foreground">
              <InfoIcon className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
              {t(`backups.reset.${r}`)}
            </p>
          ))}
          {previousKept && (
            <div role="alert" className="flex flex-col gap-2 text-small">
              <p className="flex items-start gap-2">
                <TriangleAlertIcon
                  className="mt-0.5 size-4 shrink-0 text-warning"
                  aria-hidden="true"
                />
                {t("backups.previousKept")}
              </p>
              <div className="pl-6">
                <Button
                  variant="ghost"
                  onClick={() => {
                    setOpenError(null);
                    api.openLocation({ kind: "dataDir" }).catch((e: unknown) => {
                      setOpenError(errorOf(e));
                    });
                  }}
                >
                  {t("backups.openDataFolder")}
                </Button>
              </div>
              {openError && (
                <p className="flex items-start gap-2 text-danger">
                  <CircleAlertIcon className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
                  {t("errors.openFailed.title")}
                </p>
              )}
            </div>
          )}
        </div>
      );
    }
  }
}
