import { InfoIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import type { InstallPlanDto } from "@/ipc/bindings/InstallPlanDto";
import type { ProfilePlanDto } from "@/ipc/bindings/ProfilePlanDto";
import type { PrereleaseDto } from "@/ipc/bindings/PrereleaseDto";
import type { SkippedSlotDto } from "@/ipc/bindings/SkippedSlotDto";
import { stripBidi } from "@/lib/bidi";
import { formatBytes } from "./format";
import { noteLines } from "./profileStore";

/**
 * DESIGN.md 11.17: the skipped slots and pre-release versions of a profile as an `info` block, one
 * line per reason. Nothing without notes.
 */
export function ProfileNotes({
  skipped,
  prereleases,
  game,
}: {
  skipped: SkippedSlotDto[];
  prereleases: PrereleaseDto[];
  game: string;
}) {
  const { t, i18n } = useTranslation();
  const lines = noteLines(skipped, prereleases, game, t, i18n.language);
  if (lines.length === 0) return null;
  return (
    <div data-slot="profile-notes" className="flex items-start gap-3">
      <InfoIcon className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
      <ul className="flex min-w-0 flex-col gap-1 text-small [overflow-wrap:anywhere]">
        {lines.map((l) => (
          <li key={l}>{l}</li>
        ))}
      </ul>
    </div>
  );
}

/**
 * The resolved profile before anything installs (DESIGN.md 11.17): every file of every plan as in
 * 11.14, the total, then the notes. `emptyText` stands in for the list when there is nothing to add.
 */
export function ProfilePlanView({
  plan,
  game,
  emptyText,
}: {
  plan: ProfilePlanDto;
  game: string;
  emptyText: string;
}) {
  const files = plan.plans.flatMap((p) => p.files);
  return (
    <div className="flex flex-col gap-4">
      {files.length === 0 ? (
        <p className="text-body">{emptyText}</p>
      ) : (
        <PlanFiles plans={plan.plans} />
      )}
      <ProfileNotes skipped={plan.skipped} prereleases={plan.prereleases} game={game} />
    </div>
  );
}

/** Every file of some install plans as in DESIGN.md 11.14 (profile, Hengst mod), and the total. */
export function PlanFiles({ plans }: { plans: InstallPlanDto[] }) {
  const { t, i18n } = useTranslation();
  const files = plans.flatMap((p) => p.files);
  const total = plans.reduce((sum, p) => sum + p.totalBytes, 0);
  return (
    <div className="flex flex-col gap-2">
      <h3 className="text-body font-semibold">{t("profile.planFiles")}</h3>
      <ul className="flex flex-col">
        {files.map((f) => (
          <li
            key={`${f.provider}/${f.projectId}/${f.versionId}`}
            className="grid grid-cols-[minmax(0,1fr)_auto] gap-4 border-b py-2 last:border-b-0"
          >
            <span className="flex min-w-0 flex-col">
              <bdi className="text-body [overflow-wrap:anywhere]">{stripBidi(f.title)}</bdi>
              <span className="flex flex-wrap gap-x-4 text-caption text-muted-foreground">
                {!f.explicit && <span>{t("content.plan.dependency")}</span>}
                <bdi className="[overflow-wrap:anywhere]">{stripBidi(f.versionName)}</bdi>
              </span>
            </span>
            <span className="text-small text-muted-foreground tabular-nums">
              {formatBytes(f.size, i18n.language)}
            </span>
          </li>
        ))}
      </ul>
      <p className="text-small tabular-nums">
        {t("content.plan.total", {
          count: files.length,
          size: formatBytes(total, i18n.language),
        })}
      </p>
    </div>
  );
}
