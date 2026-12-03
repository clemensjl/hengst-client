import { EllipsisIcon, LoaderCircleIcon, Trash2Icon, TriangleAlertIcon } from "lucide-react";
import { forwardRef, useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Virtuoso, type ContextProp, type ItemProps, type ListProps } from "react-virtuoso";
import { toast } from "sonner";
import { Badge } from "@/components/Badge";
import { Delayed } from "@/components/Delayed";
import { Button } from "@/components/ui/button";
import {
  AlertDialog,
  AlertDialogBody,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { Switch } from "@/components/ui/switch";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstalledItemDto } from "@/ipc/bindings/InstalledItemDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate, stripBidi } from "@/lib/bidi";
import { useMediaQuery } from "@/lib/useMediaQuery";
import { cn } from "@/lib/utils";
import { useContent } from "./contentStore";
import { LOCK_REASON_ID, modName, originText, plainName, type Lock } from "./format";
import { UpdatesBar } from "./UpdatesBar";

/** DESIGN.md 11.13: name with file name below | source | active | actions. */
const GRID = "grid grid-cols-[minmax(0,1fr)_168px_56px_40px] items-center gap-4 px-3";
/** Below 880 CSS px the source moves under the file name. */
const NARROW_GRID = "grid grid-cols-[minmax(0,1fr)_56px_40px] items-center gap-4 px-3";
/** From this many rows the list renders only what is in view (DESIGN.md 11.13). */
const VIRTUAL_FROM = 50;

interface RowProps {
  item: InstalledItemDto;
  narrow: boolean;
  lock: Lock | null;
  busy: boolean;
  onToggle: (item: InstalledItemDto, enabled: boolean) => void;
  onRemove: (item: InstalledItemDto, from: HTMLElement | null) => void;
  register: (file: string, el: HTMLElement | null) => void;
}

function Row({ item, narrow, lock, busy, onToggle, onRemove, register }: RowProps) {
  const { t } = useTranslation();
  const actionRef = useRef<HTMLElement | null>(null);
  const plain = plainName(item);
  const origin = item.missing ? (
    <span>
      <Badge>{t("content.installed.missing")}</Badge>
    </span>
  ) : (
    <span className="text-small text-muted-foreground">{originText(item, t)}</span>
  );
  return (
    <div
      className={cn(narrow ? NARROW_GRID : GRID, "min-h-16 py-2")}
      data-content-file={item.fileName}
    >
      <span className="flex min-w-0 flex-col">
        {/* Plain text, wrapped anywhere: a 200-character title stays whole and pushes nothing. */}
        <bdi className="text-body [overflow-wrap:anywhere]">{plain}</bdi>
        {/* A mod without a title is named by its file: the name says it once. */}
        {plain !== stripBidi(item.fileName) && (
          <bdi className="text-caption text-muted-foreground [overflow-wrap:anywhere]">
            {stripBidi(item.fileName)}
          </bdi>
        )}
        {narrow && <span className="mt-1">{origin}</span>}
      </span>
      {!narrow && origin}
      <span className="flex items-center">
        <Switch
          aria-label={t("content.installed.enabledFor", { name: plain })}
          aria-describedby={lock ? LOCK_REASON_ID : undefined}
          checked={item.enabled}
          disabled={lock !== null || item.missing}
          onCheckedChange={(on) => {
            if (!busy) onToggle(item, on);
          }}
        />
      </span>
      <DropdownMenu>
        <DropdownMenuTrigger
          ref={(el: HTMLElement | null) => {
            actionRef.current = el;
            register(item.fileName, el);
          }}
          aria-label={t("content.installed.actions", { name: plain })}
          render={<Button variant="ghost" size="icon" />}
        >
          <EllipsisIcon aria-hidden="true" />
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem
            disabled={lock !== null}
            aria-label={t("content.installed.remove")}
            aria-describedby={lock ? LOCK_REASON_ID : undefined}
            onClick={() => lock === null && onRemove(item, actionRef.current)}
          >
            <span className={cn("flex items-center gap-2", lock ? "" : "text-danger")}>
              <Trash2Icon className="size-4" aria-hidden="true" />
              {t("content.installed.remove")}
            </span>
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}

type Ctx = { label: string };
/** The virtualized list keeps the list semantics of the plain one. */
const VirtualList = forwardRef<HTMLDivElement, ListProps & ContextProp<Ctx>>(function VirtualList(
  { context, ...props },
  ref,
) {
  return <div ref={ref} {...props} role="list" aria-label={context.label} />;
});
function VirtualItem({
  context: _context,
  item: _item,
  ...props
}: ItemProps<InstalledItemDto> & ContextProp<Ctx>) {
  return <div {...props} role="listitem" />;
}

/** The removal of DESIGN.md 11.13: a confirmation, then the Recycle Bin. */
function RemoveDialog({
  instance,
  item,
  returnTo,
  onDone,
  onClosed,
}: {
  instance: string;
  item: InstalledItemDto;
  returnTo: HTMLElement | null;
  /** Removed: who needed it. */
  onDone: (dependents: string[]) => void;
  onClosed: (removed: boolean) => void;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(true);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ErrorDto | null>(null);
  const keepRef = useRef<HTMLButtonElement>(null);
  const running = useRef(false);
  const removed = useRef(false);

  const remove = async () => {
    // Before the first await, so a double click removes once.
    if (running.current) return;
    running.current = true;
    setBusy(true);
    setError(null);
    try {
      const answer = await api.contentRemove(instance, [item.fileName]);
      removed.current = true;
      toast(t("content.remove.done", { name: modName(item) }));
      onDone(answer.dependents);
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
        if (!next && busy) details.cancel();
        else if (!next) setOpen(false);
      }}
      onOpenChangeComplete={(isOpen) => {
        if (!isOpen) onClosed(removed.current);
      }}
    >
      <AlertDialogContent
        initialFocus={keepRef}
        finalFocus={() => (removed.current ? false : (returnTo ?? true))}
      >
        <AlertDialogTitle className="pr-0">
          {t("content.remove.title", { name: modName(item) })}
        </AlertDialogTitle>
        <AlertDialogBody className="flex flex-col gap-4">
          <AlertDialogDescription>{t("content.remove.body")}</AlertDialogDescription>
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
            onClick={() => void remove()}
          >
            {busy ? <LoaderCircleIcon className="spinner size-4" aria-hidden="true" /> : null}
            {busy ? t("content.remove.busy") : t("content.remove.confirm")}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}

/** DESIGN.md 11.13 "Installed" and 11.15 updates. */
export function InstalledList({ instance, lock }: { instance: InstanceDto; lock: Lock | null }) {
  const { t } = useTranslation();
  const installed = useContent((s) => s.installed);
  const load = useContent((s) => s.loadInstalled);
  const setEnabled = useContent((s) => s.setEnabled);
  const toggling = useContent((s) => s.toggling);
  const actionError = useContent((s) => s.actionError);
  const dismissError = useContent((s) => s.dismissActionError);
  const setTab = useContent((s) => s.setTab);
  const narrow = useMediaQuery("(width < 880px)");
  const [removing, setRemoving] = useState<{
    item: InstalledItemDto;
    from: HTMLElement | null;
  } | null>(null);
  const [warning, setWarning] = useState<string | null>(null);
  const actions = useRef(new Map<string, HTMLElement>());
  const [focusFile, setFocusFile] = useState<string | null>(null);
  const [scroller, setScroller] = useState<HTMLElement | null>(null);
  const root = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (installed.status === "idle") void load();
  }, [installed.status, load, instance.id]);
  useEffect(() => {
    setScroller(root.current?.closest<HTMLElement>('[data-slot="content-scroller"]') ?? null);
  }, []);

  const register = useCallback((file: string, el: HTMLElement | null) => {
    if (el) actions.current.set(file, el);
    else actions.current.delete(file);
  }, []);

  const list = installed.data;
  // Focus that waits for the list to show the removal (DESIGN.md 13).
  useEffect(() => {
    if (focusFile === null || !list) return;
    const target =
      actions.current.get(focusFile) ??
      root.current?.querySelector<HTMLElement>('[data-slot="updates-check"]') ??
      root.current?.querySelector<HTMLElement>("button");
    target?.scrollIntoView?.({ block: "nearest" });
    target?.focus();
    setFocusFile(null);
  }, [focusFile, list]);

  const row = (item: InstalledItemDto) => (
    <Row
      item={item}
      narrow={narrow}
      lock={lock}
      busy={toggling.includes(item.fileName)}
      onToggle={(i, on) => void setEnabled(i.fileName, on)}
      onRemove={(i, from) => setRemoving({ item: i, from })}
      register={register}
    />
  );

  let body: React.ReactNode;
  if (!list) {
    body =
      installed.status === "error" && installed.error ? (
        <ErrorPanel error={installed.error} onRetry={load} />
      ) : (
        <Delayed>
          <div aria-busy="true" className="flex flex-col">
            {[0, 1, 2].map((i) => (
              <div key={i} className={cn(GRID, "h-16")}>
                <Skeleton className="h-5 w-2/5" />
                <Skeleton className="h-5 w-24" />
                <Skeleton className="h-5 w-9" />
                <span />
              </div>
            ))}
          </div>
        </Delayed>
      );
  } else if (list.length === 0) {
    body = (
      <div className="flex max-w-120 flex-col items-start">
        <h2 className="text-heading">{t("content.installed.empty.title")}</h2>
        <p className="text-small text-muted-foreground">{t("content.installed.empty.body")}</p>
        <Button variant="primary" className="mt-4" onClick={() => setTab("discover")}>
          {t("content.installed.empty.action")}
        </Button>
      </div>
    );
  } else {
    const header = (
      <div
        aria-hidden="true"
        className={cn(
          narrow ? NARROW_GRID : GRID,
          "h-8 border-b text-caption text-muted-foreground",
        )}
      >
        <span>{t("content.installed.column.name")}</span>
        {!narrow && <span>{t("content.installed.column.origin")}</span>}
        <span>{t("content.installed.column.enabled")}</span>
        <span />
      </div>
    );
    body = (
      <div>
        {header}
        {list.length >= VIRTUAL_FROM ? (
          <Virtuoso
            data={list}
            customScrollParent={scroller ?? undefined}
            useWindowScroll={scroller === null}
            computeItemKey={(_, i) => i.fileName}
            context={{ label: t("content.installed.list") }}
            components={{ List: VirtualList, Item: VirtualItem }}
            itemContent={(_, item) => row(item)}
          />
        ) : (
          <ul aria-label={t("content.installed.list")} className="flex flex-col">
            {list.map((i) => (
              <li key={i.fileName}>{row(i)}</li>
            ))}
          </ul>
        )}
      </div>
    );
  }

  return (
    <div ref={root} className="flex flex-col gap-4">
      <UpdatesBar lock={lock} hasItems={!!list && list.length > 0} />
      {actionError && (
        <ErrorPanel
          error={actionError}
          extraAction={{ label: t("common.close"), onClick: dismissError }}
        />
      )}
      {warning && (
        <div className="flex items-start gap-2 text-small">
          <TriangleAlertIcon className="mt-0.5 size-4 shrink-0 text-warning" aria-hidden="true" />
          <span className="min-w-0 text-muted-foreground [overflow-wrap:anywhere]">{warning}</span>
          <Button variant="ghost" className="-my-2.5 ml-auto" onClick={() => setWarning(null)}>
            {t("common.close")}
          </Button>
        </div>
      )}
      {body}
      {removing && (
        <RemoveDialog
          key={removing.item.fileName}
          instance={instance.id}
          item={removing.item}
          returnTo={removing.from}
          onDone={(dependents) => {
            setWarning(
              dependents.length > 0
                ? t("content.remove.dependents", {
                    name: modName(removing.item),
                    list: dependents.map(isolate).join(", "),
                  })
                : null,
            );
          }}
          onClosed={(removed) => {
            if (removed && list) {
              const at = list.findIndex((i) => i.fileName === removing.item.fileName);
              const next = list[at + 1] ?? list[at - 1];
              setFocusFile(next?.fileName ?? "");
              void load();
            }
            setRemoving(null);
          }}
        />
      )}
    </div>
  );
}
