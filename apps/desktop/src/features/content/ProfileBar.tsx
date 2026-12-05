import { CircleAlertIcon } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { ProfilesDto } from "@/ipc/bindings/ProfilesDto";
import { api } from "@/ipc/client";
import { ApplyProfileDialog } from "./ApplyProfileDialog";
import { BenchButton } from "./BenchButton";
import { LOCK_REASON_ID, type Lock } from "./format";
import { ProfileNotes } from "./ProfilePlanView";

type Load = { status: "loading" } | { status: "ready"; data: ProfilesDto } | { status: "error" };

/**
 * DESIGN.md 11.13: above the toolbar of "Installed", "Profile: Max FPS" with "Apply profile…" and
 * the slots the applied profile left out. Nothing when no profile range covers the instance.
 */
export function ProfileBar({ instance, lock }: { instance: InstanceDto; lock: Lock | null }) {
  const { t } = useTranslation();
  const [load, setLoad] = useState<Load>({ status: "loading" });
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const read = useCallback(async () => {
    // A reread after applying keeps the line (and the focused button) until the answer is there.
    setLoad((l) => (l.status === "ready" ? l : { status: "loading" }));
    try {
      const data = await api.profilesFor(instance.id);
      if (mounted.current) setLoad({ status: "ready", data });
    } catch {
      if (mounted.current) setLoad({ status: "error" });
    }
  }, [instance.id]);
  useEffect(() => {
    void read();
  }, [read]);

  // Nothing while reading: whether a range covers the instance is known only from the answer, and
  // a placeholder would collapse again for the instances without one (the toolbar would jump).
  if (load.status === "loading") return null;
  if (load.status === "error")
    return (
      <div className="flex flex-wrap items-center gap-x-4">
        <p role="alert" className="flex items-center gap-2 text-small text-danger">
          <CircleAlertIcon className="size-4 shrink-0" aria-hidden="true" />
          {t("profile.loadFailed")}
        </p>
        <Button variant="link" onClick={() => void read()}>
          {t("common.retry")}
        </Button>
      </div>
    );
  const { data } = load;
  // Without a profile range only "Measure…" can stand here (11.18), and only where it applies.
  if (data.available.length < 2)
    return (
      <div className="flex flex-wrap items-center gap-4 empty:hidden">
        <BenchButton instance={instance} lock={lock} />
      </div>
    );
  const current = data.current;

  return (
    <div data-slot="profile-bar" className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center gap-4">
        <p className="text-body">
          {current
            ? t("profile.current", { name: t(`profile.${current.id}`) })
            : t("profile.currentNone")}
        </p>
        <Button
          ref={button}
          aria-disabled={lock ? true : undefined}
          aria-describedby={lock ? LOCK_REASON_ID : undefined}
          onClick={() => !lock && setOpen(true)}
        >
          {t("profile.apply")}
        </Button>
        <BenchButton instance={instance} lock={lock} />
      </div>
      {current && <ProfileNotes skipped={current.skipped} prereleases={[]} game={instance.game} />}
      {open && button.current && (
        <ApplyProfileDialog
          instance={instance}
          profiles={data}
          lock={lock}
          returnTo={button.current}
          onApplied={() => void read()}
          onClosed={() => setOpen(false)}
        />
      )}
    </div>
  );
}
