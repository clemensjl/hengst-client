import { LoaderCircleIcon, TriangleAlertIcon } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogTitle,
} from "@/components/ui/dialog";
import { advance, RUNNING, type Running } from "@/features/content/contentStore";
import { formatBytes, lockText, useLock } from "@/features/content/format";
import { OperationProgress } from "@/features/content/UpdatesBar";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import { loaderText } from "@/features/instances/format";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { PackPreviewDto } from "@/ipc/bindings/PackPreviewDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate, stripBidi } from "@/lib/bidi";
import { useApp } from "@/stores/app";
import { usePacks } from "./packStore";

/** At most this many names of a list show; the rest is counted ("and 12 more"). */
const SHOWN = 50;

function Names({ names }: { names: string[] }) {
  const { t } = useTranslation();
  const rest = names.length - SHOWN;
  return (
    <ul className="flex flex-col font-mono text-mono text-muted-foreground">
      {names.slice(0, SHOWN).map((n) => (
        <li key={n} dir="ltr" className="[overflow-wrap:anywhere] [unicode-bidi:isolate]">
          {stripBidi(n)}
        </li>
      ))}
      {rest > 0 && (
        <li className="font-sans text-small">{t("packs.dialog.more", { count: rest })}</li>
      )}
    </ul>
  );
}

/** DESIGN.md 11.16: what the pack brings, the import with progress and Cancel, the result. */
function ImportPackDialog({
  preview,
  onImported,
}: {
  preview: PackPreviewDto;
  onImported: (i: InstanceDto) => void;
}) {
  const { t, i18n } = useTranslation();
  const closePreview = usePacks((s) => s.closePreview);
  const lock = useLock(null);
  const [open, setOpen] = useState(true);
  const [optional, setOptional] = useState<string[]>(preview.optionalFiles);
  const [running, setRunning] = useState<Running | null>(null);
  const [failure, setFailure] = useState<ErrorDto | null>(null);
  // The import started: the preview is used up, whatever its end.
  const used = useRef(false);
  const starting = useRef(false);
  const cancelling = useRef(false);
  const mounted = useRef(true);
  useEffect(
    () => () => {
      mounted.current = false;
    },
    [],
  );
  const ids = { optional: useId(), warning: useId(), reason: useId() };
  const name = isolate(preview.name);
  const inert = lock !== null || running !== null;

  const start = async () => {
    // Before the first await: a double click imports once.
    if (inert || used.current || starting.current) return;
    starting.current = true;
    setFailure(null);
    setRunning(RUNNING);
    try {
      await api.packInstall(preview.previewId, optional, (e) => {
        if (!mounted.current) return;
        if (e.event === "imported") {
          toast(t("packs.done", { name }));
          onImported(e.data.instance);
          setOpen(false);
        } else if (e.event === "failed") {
          setRunning(null);
          setFailure(e.data.error);
        } else if (e.event === "cancelled") {
          setOpen(false);
        } else if (e.event !== "notice") {
          setRunning((r) => r && advance(r, e));
        }
      });
      used.current = true;
    } catch (e) {
      // Refused before it started (the preview is gone or expired, busy): nothing was made.
      if (!mounted.current) return;
      setRunning(null);
      setFailure(errorOf(e));
      used.current = true;
    } finally {
      starting.current = false;
    }
  };

  const cancel = async () => {
    const op = running?.op;
    if (cancelling.current || op === null || op === undefined) return;
    cancelling.current = true;
    try {
      await api.packCancel(op);
    } catch (e) {
      if (mounted.current) setFailure(errorOf(e));
    } finally {
      cancelling.current = false;
    }
  };

  const loader = preview.loader
    ? loaderText({ loader: preview.loader }, t)
    : t("instances.noLoader");
  const facts: [string, string][] = [
    [t("packs.dialog.version"), preview.versionId],
    [t("packs.dialog.game"), preview.game],
    [t("packs.dialog.loader"), loader],
    [
      t("packs.dialog.files"),
      t("packs.dialog.filesValue", {
        count: preview.fileCount,
        size: formatBytes(Number(preview.totalBytes), i18n.language),
      }),
    ],
  ];
  const done = failure !== null && used.current;

  return (
    <Dialog
      open={open}
      onOpenChange={(next, details) => {
        // While the import runs the dialog stays; Cancel stops it.
        if (!next && running) details.cancel();
        else if (!next) setOpen(false);
      }}
      onOpenChangeComplete={(isOpen) => !isOpen && closePreview(used.current)}
    >
      <DialogContent
        className="w-140"
        closeLabel={t("common.close")}
        closeBusyReason={running ? t("packs.dialog.closeBusy") : undefined}
      >
        <DialogTitle>{t("packs.dialog.title")}</DialogTitle>
        <DialogBody className="flex flex-col gap-4">
          <h3 className="text-body font-semibold [overflow-wrap:anywhere]">
            <bdi>{stripBidi(preview.name)}</bdi>
          </h3>
          <dl className="flex flex-col gap-1 text-small">
            {facts.map(([label, value]) => (
              <div key={label} className="grid grid-cols-[136px_minmax(0,1fr)] gap-4">
                <dt className="text-muted-foreground">{label}</dt>
                <dd className="tabular-nums [overflow-wrap:anywhere]">
                  <bdi>{stripBidi(value)}</bdi>
                </dd>
              </div>
            ))}
          </dl>
          {preview.overrideJars.length > 0 && (
            <div className="flex flex-col gap-2 rounded-lg border bg-surface-raised p-4">
              <p id={ids.warning} className="flex items-start gap-2 text-body font-semibold">
                <TriangleAlertIcon
                  className="mt-1 size-4 shrink-0 text-warning"
                  aria-hidden="true"
                />
                {t("packs.dialog.overrideJars", { count: preview.overrideJars.length })}
              </p>
              <p className="pl-6 text-small text-muted-foreground">
                {t("packs.dialog.overrideJarsBody")}
              </p>
              <div className="pl-6">
                <Names names={preview.overrideJars} />
              </div>
            </div>
          )}
          {preview.optionalFiles.length > 0 && (
            <fieldset className="flex flex-col gap-2" aria-describedby={ids.optional}>
              <legend className="text-label">{t("packs.dialog.optional")}</legend>
              <p id={ids.optional} className="text-small text-muted-foreground">
                {t("packs.dialog.optionalHelp")}
              </p>
              {preview.optionalFiles.map((f) => (
                <label key={f} className="flex min-h-10 items-center gap-2 text-small">
                  <Checkbox
                    checked={optional.includes(f)}
                    disabled={running !== null || used.current}
                    onCheckedChange={(on) =>
                      setOptional((cur) => (on ? [...cur, f] : cur.filter((x) => x !== f)))
                    }
                  />
                  <span
                    dir="ltr"
                    className="min-w-0 font-mono text-mono [overflow-wrap:anywhere] [unicode-bidi:isolate]"
                  >
                    {stripBidi(f)}
                  </span>
                </label>
              ))}
            </fieldset>
          )}
          {preview.skippedServerOnly.length > 0 && (
            <p className="text-small text-muted-foreground">
              {t("packs.dialog.serverOnly", { count: preview.skippedServerOnly.length })}
            </p>
          )}
          {lock && (
            <p id={ids.reason} className="text-small text-muted-foreground">
              {lockText(lock, "", t)}
            </p>
          )}
          {running && <OperationProgress running={running} />}
          {failure && <ErrorPanel error={failure} autoFocus />}
        </DialogBody>
        <DialogFooter>
          {done ? (
            <Button onClick={() => setOpen(false)}>{t("common.close")}</Button>
          ) : (
            <>
              <Button
                aria-disabled={(running !== null && running.op === null) || undefined}
                onClick={() => (running ? void cancel() : setOpen(false))}
              >
                {t("common.cancel")}
              </Button>
              <Button
                variant="primary"
                aria-disabled={inert || undefined}
                aria-describedby={lock ? ids.reason : undefined}
                onClick={() => void start()}
              >
                {running ? (
                  <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />
                ) : null}
                {running ? t("packs.dialog.importing") : t("packs.dialog.import")}
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/**
 * Where the instances view shows the import: a refused file as an ErrorPanel with "Choose
 * another file", and the dialog. After an import the new instance is selected and its row gets
 * the focus (DESIGN.md 11.16).
 */
export function ImportPackHost() {
  const { t } = useTranslation();
  const preview = usePacks((s) => s.preview);
  const chooseError = usePacks((s) => s.chooseError);
  const choose = usePacks((s) => s.choose);
  const dismiss = usePacks((s) => s.dismissChooseError);
  const imported = async (made: InstanceDto) => {
    const app = useApp.getState();
    // Best effort: the list shows the new row either way.
    await api.instanceSelect(made.id).catch(() => {});
    await app.loadInstances();
    useApp.getState().setInstanceFocus({ kind: "row", id: made.id });
  };
  return (
    <>
      {chooseError && (
        <ErrorPanel
          error={chooseError}
          autoFocus
          extraAction={{ label: t("packs.chooseAgain"), onClick: () => void choose() }}
          dismiss={{ label: t("common.close"), onClick: dismiss }}
        />
      )}
      {preview && (
        <ImportPackDialog
          key={preview.previewId}
          preview={preview}
          onImported={(i) => void imported(i)}
        />
      )}
    </>
  );
}
