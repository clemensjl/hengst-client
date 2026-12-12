import { LoaderCircleIcon } from "lucide-react";
import { type RefObject, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
  AlertDialog,
  AlertDialogBody,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import type { AccountDto } from "@/ipc/bindings/AccountDto";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { SkinProfileDto } from "@/ipc/bindings/SkinProfileDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate } from "@/lib/bidi";

/**
 * DESIGN.md 11.23: "Reset the skin of {{name}} to the default?" with named buttons; Keep holds the
 * first focus. `onDone` gets the profile after the reset.
 */
export function ResetSkin({
  account,
  from,
  fallbackFocus,
  onDone,
  onClosed,
}: {
  account: AccountDto;
  /** The button that opened it; when the reset removed it, focus goes to `fallbackFocus`. */
  from: HTMLElement;
  fallbackFocus: RefObject<HTMLElement | null>;
  onDone: (profile: SkinProfileDto) => void;
  onClosed: () => void;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorDto | null>(null);
  const keepRef = useRef<HTMLButtonElement>(null);
  // Before the first await, so a double click resets once.
  const running = useRef(false);

  const reset = async () => {
    if (running.current) return;
    running.current = true;
    setBusy(true);
    setError(null);
    try {
      onDone(await api.skinReset(account.id));
      setOpen(false);
    } catch (e) {
      setError(errorOf(e));
    } finally {
      running.current = false;
      setBusy(false);
    }
  };

  return (
    <AlertDialog
      open={open}
      onOpenChange={(next, details) => {
        // Escape and a press outside keep the skin; nothing closes while the reset runs.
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
          {t("skins.reset.title", { name: isolate(account.name) })}
        </AlertDialogTitle>
        <AlertDialogBody className="flex flex-col gap-4">
          <AlertDialogDescription>{t("skins.reset.body")}</AlertDialogDescription>
          {error && <ErrorPanel error={error} autoFocus onRetry={reset} />}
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
            onClick={() => void reset()}
          >
            {busy ? <LoaderCircleIcon className="spinner size-4" aria-hidden="true" /> : null}
            {busy ? t("skins.reset.busy") : t("skins.reset.confirm")}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
