import { ImportIcon, LoaderCircleIcon } from "lucide-react";
import { Component, lazy, Suspense, useId, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { lockText, useLock } from "@/features/content/format";
import { usePacks } from "./packStore";

/**
 * "Import modpack" (DESIGN.md 11.1): a secondary action next to "Create instance"; icon-only in the
 * narrow layout. Inert while the file dialog is open and while the app is closing.
 */
export function ImportPackButton({ narrow = false }: { narrow?: boolean }) {
  const { t } = useTranslation();
  const choosing = usePacks((s) => s.choosing);
  const choose = usePacks((s) => s.choose);
  const lock = useLock(null);
  const reasonId = useId();
  const label = choosing ? t("packs.choosing") : t("packs.import");
  const inert = choosing || lock !== null;
  const props = {
    "aria-disabled": inert || undefined,
    "aria-describedby": lock ? reasonId : undefined,
    onClick: () => !inert && void choose(),
  };
  const reason = lock && (
    <span id={reasonId} className="sr-only">
      {lockText(lock, "", t)}
    </span>
  );
  if (narrow) {
    return (
      <>
        <Tooltip>
          <TooltipTrigger render={<Button size="icon" aria-label={label} {...props} />}>
            <ImportIcon aria-hidden="true" />
          </TooltipTrigger>
          <TooltipContent side="bottom">{lock ? lockText(lock, "", t) : label}</TooltipContent>
        </Tooltip>
        {reason}
      </>
    );
  }
  return (
    <>
      <Button {...props}>
        {choosing ? (
          <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />
        ) : (
          <ImportIcon aria-hidden="true" />
        )}
        {label}
      </Button>
      {reason}
    </>
  );
}

/** The dialog and its errors are their own chunk; asked for when the instances view shows. */
const Host = lazy(() => import("./ImportPackDialog").then((m) => ({ default: m.ImportPackHost })));

/** A chunk that cannot be loaded leaves the view as it is (the preview is dropped). */
class Boundary extends Component<{ children: ReactNode }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidCatch() {
    usePacks.getState().closePreview(false);
  }
  render() {
    return this.state.failed ? null : this.props.children;
  }
}

/** Renders nothing until there is a refused file or a preview to show. */
export function LazyImportPackHost() {
  const wanted = usePacks((s) => s.preview !== null || s.chooseError !== null);
  if (!wanted) return null;
  return (
    <Boundary>
      <Suspense fallback={null}>
        <Host />
      </Suspense>
    </Boundary>
  );
}
