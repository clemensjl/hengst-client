import { lazy, Suspense, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import type { BenchOfferDto } from "@/ipc/bindings/BenchOfferDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import { api } from "@/ipc/client";
import { LOCK_REASON_ID, type Lock } from "./format";

// The dialog (checkboxes, table) loads only when it opens.
const BenchDialog = lazy(() => import("./BenchDialog").then((m) => ({ default: m.BenchDialog })));

/**
 * DESIGN.md 11.18: "Measure…" in the profile line. Only for a game version and loader the bench
 * mode covers; inert with its reason while this build ships no Hengst mod for them. Nothing while
 * the offer is read or when it cannot be read (as the profile line).
 */
export function BenchButton({ instance, lock }: { instance: InstanceDto; lock: Lock | null }) {
  const { t } = useTranslation();
  const reasonId = useId();
  const [offer, setOffer] = useState<BenchOfferDto | null>(null);
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    let live = true;
    setOffer(null);
    api.benchOffer(instance.id).then(
      (o) => live && setOffer(o),
      () => {},
    );
    return () => {
      live = false;
    };
  }, [instance.id]);

  if (!offer || offer.kind === "unsupported") return null;
  const noJar = offer.kind === "noJar";
  const inert = noJar || lock !== null;
  return (
    <>
      <Button
        ref={button}
        aria-disabled={inert || undefined}
        aria-describedby={lock ? LOCK_REASON_ID : noJar ? reasonId : undefined}
        onClick={() => !inert && setOpen(true)}
      >
        {t("bench.open")}
      </Button>
      {noJar && (
        <p id={reasonId} className="basis-full text-small text-muted-foreground">
          {t("bench.noJar", { game: instance.game })}
        </p>
      )}
      {open && offer.kind === "available" && button.current && (
        <Suspense fallback={null}>
          <BenchDialog
            instance={instance}
            profiles={offer.profiles}
            returnTo={button.current}
            onClosed={() => setOpen(false)}
          />
        </Suspense>
      )}
    </>
  );
}
