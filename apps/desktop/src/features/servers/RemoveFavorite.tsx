import { LoaderCircleIcon } from "lucide-react";
import { useRef, useState, type RefObject } from "react";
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
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { ServerDto } from "@/ipc/bindings/ServerDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate } from "@/lib/bidi";
import { LIMITS, plainText } from "./text";

/**
 * DESIGN.md 11.22 and 11.3: "Remove {name} from favorites?" (440). Only the launcher's list
 * changes; the safe "Keep" has the first focus, nothing closes while it works.
 */
export function RemoveFavorite({
  server,
  from,
  fallbackFocus,
  onRemoved,
  onClosed,
}: {
  server: ServerDto;
  /** The row button that asked; focus goes back there when it is still in the list. */
  from: HTMLElement;
  /** Where focus goes when the row that asked is gone. */
  fallbackFocus: RefObject<HTMLElement | null>;
  onRemoved: () => Promise<unknown>;
  onClosed: () => void;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorDto | null>(null);
  const keepRef = useRef<HTMLButtonElement>(null);
  // Before the first await, so a double click removes once.
  const working = useRef(false);

  const run = async () => {
    if (working.current) return;
    working.current = true;
    setBusy(true);
    setError(null);
    try {
      await api.serverFavoriteRemove(server.address);
      await onRemoved();
      setOpen(false);
    } catch (e) {
      const dto = errorOf(e);
      setError(dto);
      // Already gone elsewhere: the list shows it.
      if (dto.code === "serverNotFound") void onRemoved();
    } finally {
      working.current = false;
      setBusy(false);
    }
  };

  return (
    <AlertDialog
      open={open}
      onOpenChange={(next, details) => {
        if (!next && !busy) setOpen(false);
        else if (!next) details.cancel();
      }}
      onOpenChangeComplete={(isOpen) => !isOpen && onClosed()}
    >
      <AlertDialogContent
        initialFocus={keepRef}
        finalFocus={() => (from.isConnected ? from : (fallbackFocus.current ?? true))}
      >
        <AlertDialogTitle className="pr-0">
          {t("servers.removeDialog.title", {
            name: isolate(plainText(server.name, LIMITS.name)),
          })}
        </AlertDialogTitle>
        <AlertDialogBody className="flex flex-col gap-4">
          <AlertDialogDescription>{t("servers.removeDialog.body")}</AlertDialogDescription>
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
            {busy ? t("servers.removeDialog.busy") : t("servers.removeDialog.confirm")}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
