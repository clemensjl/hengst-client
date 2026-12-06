import {
  ChevronDownIcon,
  FileArchiveIcon,
  FolderInputIcon,
  ImportIcon,
  LoaderCircleIcon,
} from "lucide-react";
import { Component, lazy, Suspense, useId, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { lockText, useLock } from "@/features/content/format";
import { usePacks } from "@/features/packs/packStore";
import { useImports } from "./importStore";

/**
 * "Import" (DESIGN.md 11.1): a secondary menu next to "Create instance" with the modpack file
 * (11.16) and another launcher (11.21); icon-only in the narrow layout. Inert, and it does not
 * open, while the modpack file dialog is open and while the app is closing.
 */
export function ImportMenu({ narrow = false }: { narrow?: boolean }) {
  const { t } = useTranslation();
  const choosing = usePacks((s) => s.choosing);
  const choose = usePacks((s) => s.choose);
  const openLauncher = useImports((s) => s.openDialog);
  const lock = useLock(null);
  const reasonId = useId();
  const [open, setOpen] = useState(false);
  const label = choosing ? t("packs.choosing") : t("packs.menu");
  const inert = choosing || lock !== null;
  const trigger = {
    // Where focus returns when the launcher dialog closes without an import.
    "data-import-menu": "",
    "aria-disabled": inert || undefined,
    "aria-describedby": lock ? reasonId : undefined,
  };
  const reason = lock && (
    <span id={reasonId} className="sr-only">
      {lockText(lock, "", t)}
    </span>
  );
  const content = (
    <DropdownMenuContent align="end">
      <DropdownMenuItem onClick={() => void choose()}>
        <FileArchiveIcon aria-hidden="true" />
        {t("packs.fromFile")}
      </DropdownMenuItem>
      <DropdownMenuItem onClick={openLauncher}>
        <FolderInputIcon aria-hidden="true" />
        {t("packs.fromLauncher")}
      </DropdownMenuItem>
    </DropdownMenuContent>
  );
  const menu = (children: ReactNode) => (
    <DropdownMenu open={open && !inert} onOpenChange={(next) => setOpen(next && !inert)}>
      {children}
      {content}
    </DropdownMenu>
  );
  if (narrow) {
    return (
      <>
        {menu(
          <Tooltip>
            <TooltipTrigger
              render={
                <DropdownMenuTrigger
                  aria-label={label}
                  {...trigger}
                  render={<Button size="icon" />}
                />
              }
            >
              <ImportIcon aria-hidden="true" />
            </TooltipTrigger>
            <TooltipContent side="bottom">{lock ? lockText(lock, "", t) : label}</TooltipContent>
          </Tooltip>,
        )}
        {reason}
      </>
    );
  }
  return (
    <>
      {menu(
        <DropdownMenuTrigger {...trigger} render={<Button />}>
          {choosing ? (
            <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />
          ) : (
            <ImportIcon aria-hidden="true" />
          )}
          {label}
          <ChevronDownIcon aria-hidden="true" />
        </DropdownMenuTrigger>,
      )}
      {reason}
    </>
  );
}

/** The dialog is its own chunk; asked for when it is wanted open. */
const Dialog = lazy(() => import("./LauncherImportDialog"));

/** A chunk that cannot be loaded leaves the view as it is (the dialog is no longer wanted). */
class Boundary extends Component<{ children: ReactNode }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidCatch() {
    useImports.getState().close();
  }
  render() {
    return this.state.failed ? null : this.props.children;
  }
}

/** Renders nothing until "From another launcher…" was chosen. */
export function LazyLauncherImportHost() {
  const open = useImports((s) => s.open);
  if (!open) return null;
  return (
    <Boundary>
      <Suspense fallback={null}>
        <Dialog />
      </Suspense>
    </Boundary>
  );
}
