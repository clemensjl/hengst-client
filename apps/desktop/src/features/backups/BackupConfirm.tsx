import { LoaderCircleIcon } from "lucide-react";
import { useEffect, useRef, useState, type RefObject } from "react";
import { useTranslation } from "react-i18next";
import {
  AlertDialog,
  AlertDialogBody,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import type { BackupDto } from "@/ipc/bindings/BackupDto";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { RestoredDto } from "@/ipc/bindings/RestoredDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate } from "@/lib/bidi";

/**
 * A restore or delete waiting for its yes. `other` is the second question of a restore: the backup
 * is of an earlier instance with the same id; only its yes sends `otherInstance: true`.
 */
export interface Confirming {
  kind: "restore" | "delete";
  step: "confirm" | "other";
  backup: BackupDto;
  /** The row button that asked; focus goes back there when it is still in the list. */
  from: HTMLElement;
}

/**
 * DESIGN.md 11.19 and 11.3: the confirmation of a restore (and its second question for an earlier
 * instance) or a delete. The safe "Keep" has the first focus; nothing closes while it works.
 */
export function BackupConfirm({
  instance,
  confirming,
  date,
  fallbackFocus,
  onStep,
  onRestored,
  onDeleted,
  onGone,
  onClosed,
}: {
  instance: InstanceDto;
  confirming: Confirming;
  date: string;
  /** Where focus goes when the row that asked is gone. */
  fallbackFocus: RefObject<HTMLElement | null>;
  onStep: (next: Confirming) => void;
  onRestored: (restored: RestoredDto, backup: BackupDto) => void;
  onDeleted: () => Promise<unknown>;
  /** The backup is no longer there: the list reloads. */
  onGone: () => Promise<unknown>;
  onClosed: () => void;
}) {
  const { t } = useTranslation();
  const { kind, step, backup, from } = confirming;
  const [open, setOpen] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorDto | null>(null);
  const keepRef = useRef<HTMLButtonElement>(null);
  // Before the first await, so a double click acts once.
  const working = useRef(false);

  // The second question replaces the first in the same dialog: the safe button gets focus again.
  useEffect(() => {
    if (step === "other") keepRef.current?.focus();
  }, [step]);

  const run = async () => {
    if (working.current) return;
    // A backup of an earlier instance: first its own question, nothing is sent yet.
    if (kind === "restore" && step === "confirm" && backup.otherInstance) {
      setError(null);
      onStep({ ...confirming, step: "other" });
      return;
    }
    working.current = true;
    setBusy(true);
    setError(null);
    try {
      if (kind === "restore") {
        const restored = await api.backupRestore(instance.id, backup.name, step === "other");
        onRestored(restored, backup);
      } else {
        await api.backupDelete(instance.id, backup.name);
        await onDeleted();
      }
      setOpen(false);
    } catch (e) {
      const dto = errorOf(e);
      if (dto.code === "backupOtherInstance" && step === "confirm") {
        // The list was older than the backup's origin: ask, never try again on our own.
        onStep({ ...confirming, step: "other" });
      } else {
        setError(dto);
        if (dto.code === "backupNotFound") void onGone();
      }
    } finally {
      working.current = false;
      setBusy(false);
    }
  };

  const name = isolate(instance.name);
  const other = step === "other";
  const title =
    kind === "delete"
      ? t("backups.deleteDialog.title", { date })
      : other
        ? t("backups.otherDialog.title")
        : t("backups.restoreDialog.title", { date });
  const body =
    kind === "delete"
      ? t("backups.deleteDialog.body")
      : other
        ? t("backups.otherDialog.body", { name, date })
        : t("backups.restoreDialog.body", { name });
  const confirm =
    kind === "delete"
      ? busy
        ? t("backups.deleteDialog.busy")
        : t("backups.deleteDialog.confirm")
      : busy
        ? t("backups.restoreDialog.busy")
        : other
          ? t("backups.otherDialog.confirm")
          : t("backups.restoreDialog.confirm");

  return (
    <AlertDialog
      open={open}
      onOpenChange={(next, details) => {
        // Escape and a press outside keep everything; nothing closes while it works.
        if (!next && !busy) setOpen(false);
        else if (!next) details.cancel();
      }}
      onOpenChangeComplete={(isOpen) => !isOpen && onClosed()}
    >
      <AlertDialogContent
        initialFocus={keepRef}
        finalFocus={() => (from.isConnected ? from : (fallbackFocus.current ?? true))}
      >
        <AlertDialogTitle className="pr-0">{title}</AlertDialogTitle>
        <AlertDialogBody className="flex flex-col gap-4">
          <AlertDialogDescription>{body}</AlertDialogDescription>
          {error && <ErrorPanel error={error} autoFocus />}
        </AlertDialogBody>
        <AlertDialogFooter>
          <Button
            ref={keepRef}
            aria-disabled={busy || undefined}
            onClick={() => !busy && setOpen(false)}
          >
            {t("common.keep")}
          </Button>
          <Button
            variant="destructive"
            aria-disabled={busy || undefined}
            onClick={() => void run()}
          >
            {busy && <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />}
            {confirm}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
