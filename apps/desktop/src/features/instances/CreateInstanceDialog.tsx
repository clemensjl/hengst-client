import { CircleAlertIcon, LoaderCircleIcon, TriangleAlertIcon, WifiOffIcon } from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Segments, type SegmentOption } from "@/components/Segments";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Combobox,
  ComboboxContent,
  ComboboxEmpty,
  ComboboxItem,
  ComboboxList,
  ComboboxSearch,
  ComboboxTrigger,
} from "@/components/ui/combobox";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectItemText,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Badge } from "@/components/Badge";
import { describeError } from "@/features/errors/errorCopy";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { LoaderInfoDto } from "@/ipc/bindings/LoaderInfoDto";
import type { LoaderKindDto } from "@/ipc/bindings/LoaderKindDto";
import type { LoaderVersionsDto } from "@/ipc/bindings/LoaderVersionsDto";
import type { ProfileIdDto } from "@/ipc/bindings/ProfileIdDto";
import type { ProfilePlanDto } from "@/ipc/bindings/ProfilePlanDto";
import { Skeleton } from "@/components/ui/skeleton";
import type { Running } from "@/features/content/contentStore";
import { PlanFiles, ProfilePlanView } from "@/features/content/ProfilePlanView";
import { runPlans, runProfile } from "@/features/content/profileStore";
import { Switch } from "@/components/ui/switch";
import type { CompanionOfferDto } from "@/ipc/bindings/CompanionOfferDto";
import type { CompanionPlanDto } from "@/ipc/bindings/CompanionPlanDto";
import { OperationProgress } from "@/features/content/UpdatesBar";
import type { VersionFilter } from "@/ipc/bindings/VersionFilter";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate } from "@/lib/bidi";
import { useApp, type InstanceDraft } from "@/stores/app";
import { MAX_NAME, nameLength, nameProblem, suggestName, trimName } from "./naming";
import { DEFAULT_FILTER, filterVersions } from "./versionFilter";

/** The whole version list; the dialog filters it itself, so a filter change needs no request. */
const ALL_KINDS: VersionFilter = { release: true, snapshot: true, beta: true, alpha: true };
const KINDS = ["release", "snapshot", "beta", "alpha"] as const;
const PROFILES: ProfileIdDto[] = ["maxFps", "balanced", "vanilla"];
/** The codes that mean "no connection" (DESIGN.md 10.5, 10.6). */
const OFFLINE = ["offline", "network"];
/** DESIGN.md 10.7: the counter shows from 80 % of the limit. */
const COUNTER_FROM = Math.ceil(MAX_NAME * 0.8);

const NEW_DRAFT: InstanceDraft = {
  game: null,
  filter: DEFAULT_FILTER,
  loader: "none",
  loaderVersion: null,
  name: "",
  nameEdited: false,
};

interface LoaderVersions {
  /** `<kind>|<game>`: an answer for another choice is dropped. */
  key: string;
  status: "loading" | "ready" | "error";
  data?: LoaderVersionsDto;
  error?: ErrorDto;
}

/** An inline error with "Try again" as a link button (DESIGN.md 10.5, 10.11). */
function InlineError({ id, text, onRetry }: { id: string; text: string; onRetry: () => void }) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-wrap items-center gap-x-4">
      <p id={id} role="alert" className="flex items-center gap-2 text-small text-danger">
        <CircleAlertIcon className="size-4 shrink-0" aria-hidden="true" />
        {text}
      </p>
      <Button variant="link" onClick={onRetry}>
        {t("common.retry")}
      </Button>
    </div>
  );
}

function RecommendedBadge({ children }: { children: string }) {
  return (
    <span className="inline-flex h-5 items-center rounded-pill bg-hover px-2 text-badge whitespace-nowrap text-foreground">
      {children}
    </span>
  );
}

/** DESIGN.md 11.2, 10.5 to 10.7. Width 560; a press outside never closes it. */
export function CreateInstanceDialog() {
  const { t } = useTranslation();
  const open = useApp((s) => s.createOpen);
  const closeCreate = useApp((s) => s.closeCreate);
  const [busy, setBusy] = useState(false);
  const triggerRef = useRef<HTMLButtonElement>(null);
  // Created: focus goes to the new row (the list moves it there), not back to the trigger.
  const created = useRef(false);

  // Created with a profile or the Hengst mod: the dialog stays for that step (DESIGN.md 11.17, 11.2).
  const [stage, setStage] = useState<{
    made: InstanceDto;
    profile: ProfileIdDto;
    companion: boolean;
  } | null>(null);

  /** The instance exists: focus its row, say so, close. */
  const finish = (made: InstanceDto, partial = false) => {
    const app = useApp.getState();
    created.current = true;
    app.setInstanceFocus({ kind: "row", id: made.id });
    const name = isolate(made.name);
    toast(partial ? t("profile.createdPartial", { name }) : t("instances.created", { name }));
    closeCreate();
    void app.loadInstances();
  };

  const onCreated = (made: InstanceDto, profile: ProfileIdDto, companion: boolean) => {
    const app = useApp.getState();
    app.setInstanceDraft(null);
    if (profile === "vanilla" && !companion) {
      finish(made);
      return;
    }
    // The list shows the new instance already; the profile and the mod install into it.
    void app.loadInstances();
    setStage({ made, profile, companion });
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next, details) => {
        if (next) return;
        // Escape and the close button keep the draft; a press outside never closes; nothing
        // closes while the instance is being created or its profile installed.
        if (details.reason === "outside-press" || busy) {
          details.cancel();
          return;
        }
        if (stage) finish(stage.made);
        else closeCreate();
      }}
      onOpenChangeComplete={(isOpen) => {
        if (isOpen) created.current = false;
        else setStage(null);
      }}
    >
      <DialogContent
        className="w-140"
        closeLabel={t("common.close")}
        closeBusyReason={
          busy ? (stage ? t("content.plan.closeBusy") : t("instances.form.closeBusy")) : undefined
        }
        // The version trigger, also while the list loads: it is only aria-disabled then, so it
        // can hold focus from the first moment (DESIGN.md 11.2).
        initialFocus={triggerRef}
        finalFocus={() => !created.current}
      >
        {stage ? (
          <>
            <DialogTitle>
              {stage.profile === "vanilla"
                ? t("companion.stepTitle", { name: isolate(stage.made.name) })
                : t("profile.stepTitle", { name: isolate(stage.made.name) })}
            </DialogTitle>
            <ProfileStep
              made={stage.made}
              profile={stage.profile}
              companion={stage.companion}
              setBusy={setBusy}
              onDone={(partial) => finish(stage.made, partial)}
              onClose={() => finish(stage.made)}
            />
          </>
        ) : (
          <>
            <DialogTitle>{t("instances.create")}</DialogTitle>
            {/* Mounted with the panel: each opening starts from the draft. */}
            <CreateForm
              triggerRef={triggerRef}
              busy={busy}
              setBusy={setBusy}
              onCancel={closeCreate}
              onCreated={onCreated}
            />
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}

type PlanLoad =
  | { status: "loading" }
  | { status: "ready"; plan: { kind: "profile"; dto: ProfilePlanDto } | CompanionPlanLoad }
  | { status: "error"; error: ErrorDto };
type CompanionPlanLoad = { kind: "companion"; dto: CompanionPlanDto };

/**
 * DESIGN.md 11.17 and 11.2 in the create dialog: the instance exists; the profile is resolved and
 * shown with its notes (or, with Vanilla, the Hengst mod's plan), and installs only on the primary
 * click. With the Hengst mod on, it is planned and installed right after the profile, in the same
 * progress. A failure keeps the instance and says so, with "Try again" (a new plan of what is
 * still missing: a plan works once) and "Close".
 */
function ProfileStep({
  made,
  profile,
  companion,
  setBusy,
  onDone,
  onClose,
}: {
  made: InstanceDto;
  profile: ProfileIdDto;
  companion: boolean;
  setBusy: (busy: boolean) => void;
  onDone: (partial: boolean) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const failedId = useId();
  const planningId = useId();
  // What is still to install: the profile (then the mod, if chosen) or only the mod.
  const [phase, setPhase] = useState<"profile" | "companion">(
    profile === "vanilla" ? "companion" : "profile",
  );
  const [load, setLoad] = useState<PlanLoad>({ status: "loading" });
  const [running, setRunning] = useState<Running | null>(null);
  const [working, setWorking] = useState(false);
  const [failure, setFailure] = useState<ErrorDto | "cancelled" | null>(null);
  const partial = useRef(false);
  const installing = useRef(false);
  const primaryRef = useRef<HTMLButtonElement>(null);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    // The create button this step replaced had focus: the step's primary action takes it.
    primaryRef.current?.focus();
    return () => {
      mounted.current = false;
    };
  }, []);

  const resolve = useCallback(async () => {
    setLoad({ status: "loading" });
    setFailure(null);
    try {
      const plan =
        phase === "profile"
          ? { kind: "profile" as const, dto: await api.profilePlan(made.id, profile) }
          : { kind: "companion" as const, dto: await api.companionPlan(made.id) };
      if (mounted.current) setLoad({ status: "ready", plan });
    } catch (e) {
      if (mounted.current) setLoad({ status: "error", error: errorOf(e) });
    }
  }, [made.id, profile, phase]);
  useEffect(() => {
    // A phase change during an install plans the mod there, not here.
    if (!installing.current) void resolve();
  }, [resolve]);

  const plan = load.status === "ready" && !failure ? load.plan : null;

  /** Plans and installs the Hengst mod; the outcome of the whole step. */
  const installCompanion = async (
    known: CompanionPlanDto | null,
  ): Promise<ErrorDto | "cancelled" | null> => {
    let dto = known;
    if (!dto) {
      try {
        dto = await api.companionPlan(made.id);
      } catch (e) {
        return errorOf(e);
      }
    }
    const outcome = await runPlans(
      dto.plans.map((p) => p.planId),
      (r) => mounted.current && setRunning(r),
    );
    if (mounted.current) setRunning(null);
    if (outcome.kind === "done") return null;
    return outcome.kind === "failed" ? outcome.error : "cancelled";
  };

  const install = async () => {
    // Before the first await: a double click installs once.
    if (installing.current || !plan) return;
    installing.current = true;
    setBusy(true);
    setWorking(true);
    try {
      let result: ErrorDto | "cancelled" | null;
      if (plan.kind === "profile") {
        const outcome = await runProfile(plan.dto, (r) => mounted.current && setRunning(r));
        if (!mounted.current) return;
        partial.current = plan.dto.skipped.some((s) => s.reason.kind !== "installed");
        if (outcome.kind !== "done")
          result = outcome.kind === "failed" ? outcome.error : "cancelled";
        else if (!companion) result = null;
        else {
          // The profile is in (it may have brought the API mod): only now is the mod planned.
          setPhase("companion");
          result = await installCompanion(null);
        }
      } else {
        result = await installCompanion(plan.dto);
      }
      if (!mounted.current) return;
      if (result === null) onDone(partial.current);
      else setFailure(result);
    } finally {
      installing.current = false;
      setBusy(false);
      setWorking(false);
    }
  };

  const cancel = () => {
    if (running?.op != null && !running.cancelRefused)
      api.contentCancel(running.op).then(
        (stopped) =>
          !stopped && mounted.current && setRunning((r) => r && { ...r, cancelRefused: true }),
        () => {},
      );
  };

  const failed = load.status === "error" || failure !== null;
  const error = load.status === "error" ? load.error : failure !== "cancelled" ? failure : null;

  return (
    <>
      <DialogBody className="flex flex-col gap-4">
        {load.status === "loading" && (
          <div aria-busy="true" className="flex flex-col gap-2">
            <p id={planningId} className="text-small text-muted-foreground">
              {phase === "profile" ? t("profile.planning") : t("content.plan.loading")}
            </p>
            <Skeleton className="h-12 w-full" />
          </div>
        )}
        {failed && (
          <div className="flex flex-col gap-2">
            <InlineError
              id={failedId}
              text={phase === "profile" ? t("profile.notInstalled") : t("companion.notInstalled")}
              onRetry={() => void resolve()}
            />
            {failure === "cancelled" && (
              <p className="text-small text-muted-foreground">{t("profile.cancelled")}</p>
            )}
            {error && <ErrorPanel error={error} />}
          </div>
        )}
        {plan?.kind === "profile" && (
          <ProfilePlanView
            plan={plan.dto}
            game={made.game}
            emptyText={t("profile.nothingAvailable")}
          />
        )}
        {plan?.kind === "profile" && companion && (
          <p className="text-small text-muted-foreground">{t("companion.after")}</p>
        )}
        {plan?.kind === "companion" && <PlanFiles plans={plan.dto.plans} />}
        {running && <OperationProgress running={running} />}
      </DialogBody>
      <DialogFooter>
        {running || working ? (
          <Button
            aria-disabled={!running || running.op === null || running.cancelRefused || undefined}
            onClick={cancel}
          >
            {t("common.cancel")}
          </Button>
        ) : (
          <Button onClick={onClose}>{t("common.close")}</Button>
        )}
        <Button
          ref={primaryRef}
          variant="primary"
          aria-disabled={!plan || working || undefined}
          aria-describedby={failed ? failedId : load.status === "loading" ? planningId : undefined}
          className="aria-disabled:border-border aria-disabled:bg-hover aria-disabled:text-text-disabled aria-disabled:hover:bg-hover aria-disabled:active:bg-hover"
          onClick={() => void install()}
        >
          {working && <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />}
          {working
            ? t("profile.installing")
            : phase === "companion"
              ? t("companion.install")
              : companion
                ? t("companion.installBoth")
                : t("profile.install")}
        </Button>
      </DialogFooter>
    </>
  );
}

function CreateForm({
  triggerRef,
  busy,
  setBusy,
  onCancel,
  onCreated,
}: {
  triggerRef: React.RefObject<HTMLButtonElement | null>;
  busy: boolean;
  setBusy: (busy: boolean) => void;
  onCancel: () => void;
  onCreated: (made: InstanceDto, profile: ProfileIdDto, companion: boolean) => void;
}) {
  const { t, i18n } = useTranslation();
  const id = useId();
  const ids = {
    versionLabel: `${id}-vl`,
    version: `${id}-v`,
    versionNote: `${id}-vn`,
    loaderLabel: `${id}-ll`,
    loaderKinds: `${id}-lk`,
    loaderVersionLabel: `${id}-lvl`,
    loaderVersion: `${id}-lv`,
    loaderNote: `${id}-ln`,
    name: `${id}-n`,
    nameHelp: `${id}-nh`,
    profileLabel: `${id}-pl`,
    profileHelp: `${id}-ph`,
    companionHelp: `${id}-ch`,
  };
  const versions = useApp((s) => s.versions);
  const stale = useApp((s) => s.versionsStale);
  const loadVersions = useApp((s) => s.loadVersions);
  const draft = useApp((s) => s.instanceDraft) ?? NEW_DRAFT;
  const setDraft = useApp((s) => s.setInstanceDraft);
  const update = (change: Partial<InstanceDraft>) =>
    setDraft({ ...(useApp.getState().instanceDraft ?? NEW_DRAFT), ...change });

  const [query, setQuery] = useState("");
  const [kinds, setKinds] = useState<LoaderInfoDto[] | null>(null);
  const [kindsError, setKindsError] = useState<ErrorDto | null>(null);
  const [loaderVersions, setLoaderVersions] = useState<LoaderVersions | null>(null);
  const [validated, setValidated] = useState(false);
  const [error, setError] = useState<ErrorDto | null>(null);
  const nameRef = useRef<HTMLInputElement>(null);
  // Before the first await: the second click of a double click creates nothing.
  const running = useRef(false);

  useEffect(() => {
    const s = useApp.getState().versions;
    if (s.status !== "ready" && s.status !== "loading") void loadVersions(ALL_KINDS);
  }, [loadVersions]);

  // Mounted: false once the dialog went away, so a late answer changes nothing. Set in the setup
  // too: StrictMode runs setup, cleanup, setup, and the second setup must undo the cleanup.
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const loadKinds = useCallback(() => {
    setKindsError(null);
    api.loaderKinds().then(
      (k) => mounted.current && setKinds(k),
      (e: unknown) => mounted.current && setKindsError(errorOf(e)),
    );
  }, []);
  useEffect(() => loadKinds(), [loadKinds]);
  // The pairs the Hengst mod exists for; none (or no answer) means the field does not show.
  const [offer, setOffer] = useState<CompanionOfferDto | null>(null);
  useEffect(() => {
    api.companionOffer().then(
      (o) => mounted.current && setOffer(o),
      () => {},
    );
  }, []);
  const [versionsOpen, setVersionsOpen] = useState(false);

  const all = versions.data?.versions ?? [];
  const kindOf = new Map(all.map((v) => [v.id, v.kind]));
  const game = draft.game ?? versions.data?.latestRelease ?? null;
  const loaderInfo =
    draft.loader === "none" ? null : (kinds?.find((k) => k.kind === draft.loader) ?? null);
  const key = draft.loader !== "none" && game ? `${draft.loader}|${game}` : null;

  const fetchLoaderVersions = useCallback((kind: LoaderKindDto, forGame: string, k: string) => {
    setLoaderVersions({ key: k, status: "loading" });
    api.loaderVersions(kind, forGame).then(
      (data) =>
        setLoaderVersions((cur) => (cur?.key === k ? { key: k, status: "ready", data } : cur)),
      (e: unknown) =>
        setLoaderVersions((cur) =>
          cur?.key === k ? { key: k, status: "error", error: errorOf(e) } : cur,
        ),
    );
  }, []);

  useEffect(() => {
    if (key && game && draft.loader !== "none" && loaderVersions?.key !== key) {
      fetchLoaderVersions(draft.loader, game, key);
    }
  }, [key, game, draft.loader, loaderVersions?.key, fetchLoaderVersions]);

  const current = key && loaderVersions?.key === key ? loaderVersions : null;
  const ready = current?.status === "ready" ? current.data! : null;
  const loaderVersion = ready
    ? draft.loaderVersion && ready.versions.some((v) => v.id === draft.loaderVersion)
      ? draft.loaderVersion
      : ready.recommended
    : null;

  // Without a loader only Vanilla; with one the chosen profile, Max FPS until one is chosen.
  const profile: ProfileIdDto = draft.loader === "none" ? "vanilla" : (draft.profile ?? "maxFps");
  const profiles: SegmentOption<ProfileIdDto>[] = PROFILES.map((p) => ({
    value: p,
    label: t(`profile.${p}`),
    disabled: draft.loader === "none" && p !== "vanilla",
  }));

  // The Hengst mod: on by default where it exists for the version and loader, else off and why.
  const pairs = offer?.pairs ?? [];
  const companionFits = pairs.some((p) => p.game === game && p.loader === draft.loader);
  const companion = companionFits && (draft.companion ?? true);
  const companionWhy = companionFits
    ? t("companion.form.help")
    : draft.loader !== "fabric" && draft.loader !== "legacy-fabric"
      ? t("companion.form.needsLoader")
      : t("companion.form.versions", {
          list: new Intl.ListFormat(i18n.language, { type: "conjunction" }).format(
            pairs.map((p) =>
              t("companion.form.pair", {
                game: isolate(p.game),
                loader: kinds?.find((k) => k.kind === p.loader)?.displayName ?? p.loader,
              }),
            ),
          ),
        });

  const name = draft.nameEdited ? draft.name : game ? suggestName(game, loaderInfo) : "";
  const problem = nameProblem(name);
  const shownProblem = validated ? problem : null;
  // The name field with its error line, brought into view of the scrolling body when the error
  // shows while the field has focus or a create was refused (at 1366 × 768 the line lay below it).
  const nameGroupRef = useRef<HTMLDivElement>(null);
  const [revealName, setRevealName] = useState(0);
  useEffect(() => {
    if (shownProblem && (revealName > 0 || document.activeElement === nameRef.current))
      nameGroupRef.current?.scrollIntoView({ block: "nearest" });
  }, [shownProblem, revealName]);
  // The check and the counter count the same string the backend keeps.
  const count = nameLength(name);

  // Why "Create instance" cannot be used now: the id of the text that says so (DESIGN.md 10.0).
  let blockedBy: string | null = null;
  if (!versions.data) blockedBy = versions.status === "error" ? ids.versionNote : ids.version;
  else if (!game) blockedBy = ids.version;
  else if (draft.loader !== "none" && !ready)
    blockedBy = current?.status === "error" ? ids.loaderNote : ids.loaderVersion;

  const submit = async () => {
    if (running.current || blockedBy || !game) return;
    if (problem) {
      setValidated(true);
      nameRef.current?.focus();
      setRevealName((n) => n + 1);
      return;
    }
    running.current = true;
    setBusy(true);
    setError(null);
    try {
      const made = await api.instanceCreate({
        name: trimName(name),
        game,
        // Slugs and versions only; the display name stays in the backend.
        loader: draft.loader === "none" ? null : { kind: draft.loader, version: loaderVersion },
      });
      onCreated(made, profile, companion);
    } catch (e) {
      setError(errorOf(e));
    } finally {
      running.current = false;
      setBusy(false);
    }
  };

  const filtered = filterVersions(all, draft.filter, query);
  const filteredIds = filtered.map((v) => v.id);
  // "Reset filters" only where resetting shows more.
  const resetHelps = filterVersions(all, DEFAULT_FILTER, query).length > filtered.length;

  const loaders: SegmentOption<LoaderKindDto | "none">[] = [
    { value: "none", label: t("instances.noLoader") },
    ...(kinds ?? []).map((k) => ({ value: k.kind, label: k.displayName })),
  ];

  const loaderError = current?.status === "error" ? current.error! : null;
  const noBuilds = loaderError?.code === "noLoaderVersions" ? describeError(loaderError, t) : null;

  return (
    <>
      <DialogBody className="flex flex-col gap-4">
        <div className="flex flex-col gap-2">
          <Label id={ids.versionLabel}>{t("instances.form.version")}</Label>
          <Combobox<string>
            items={filteredIds}
            filteredItems={filteredIds}
            value={game}
            onValueChange={(v) => {
              if (typeof v === "string") update({ game: v, loaderVersion: null });
            }}
            inputValue={query}
            onInputValueChange={setQuery}
            // Without a list it does not open: the trigger says why.
            open={versionsOpen && versions.data !== undefined}
            onOpenChange={(next) => setVersionsOpen(next && versions.data !== undefined)}
          >
            <ComboboxTrigger
              ref={triggerRef}
              id={ids.version}
              aria-labelledby={`${ids.versionLabel} ${ids.version}`}
              aria-disabled={versions.data ? undefined : true}
              className="aria-disabled:border-border aria-disabled:bg-card aria-disabled:text-text-disabled aria-disabled:hover:border-border"
            >
              <span className="truncate">
                {!versions.data
                  ? versions.status === "error"
                    ? t("instances.form.chooseVersion")
                    : t("instances.form.versionsLoading")
                  : (game ?? t("instances.form.chooseVersion"))}
              </span>
            </ComboboxTrigger>
            <ComboboxContent>
              <ComboboxSearch
                placeholder={t("instances.form.search")}
                aria-labelledby={ids.versionLabel}
              />
              {/* The empty text is a live region; the button stays outside it. */}
              <ComboboxEmpty>
                <p className="px-3 py-2 text-small text-muted-foreground [overflow-wrap:anywhere]">
                  {query.trim()
                    ? t("instances.form.noMatch", { query: query.trim() })
                    : t("instances.form.allFiltered")}
                </p>
              </ComboboxEmpty>
              {filteredIds.length === 0 && resetHelps && (
                <Button
                  variant="ghost"
                  className="self-start"
                  onClick={() => update({ filter: DEFAULT_FILTER })}
                >
                  {t("instances.form.resetFilters")}
                </Button>
              )}
              <ComboboxList>
                {(v: string) => (
                  <ComboboxItem key={v} value={v}>
                    <span className="min-w-0 truncate tabular-nums">{v}</span>
                    {kindOf.get(v) !== "release" && (
                      <span className="ml-auto text-caption text-muted-foreground">
                        {t(`instances.form.kind.${kindOf.get(v)}`)}
                      </span>
                    )}
                  </ComboboxItem>
                )}
              </ComboboxList>
            </ComboboxContent>
          </Combobox>
          {versions.status === "error" && !versions.data && versions.error ? (
            <InlineError
              id={ids.versionNote}
              text={
                OFFLINE.includes(versions.error.code)
                  ? t("errors.versionsOffline")
                  : t("errors.versionsFailed")
              }
              onRetry={() => void loadVersions(ALL_KINDS)}
            />
          ) : versions.data && stale ? (
            <p className="flex items-center gap-2 text-caption text-muted-foreground">
              {stale === "offline" && (
                <WifiOffIcon className="size-4 shrink-0" aria-hidden="true" />
              )}
              {stale === "offline"
                ? t("instances.form.offlineCached")
                : t("instances.form.staleCached")}
            </p>
          ) : null}
          <div
            role="group"
            aria-label={t("instances.form.filters")}
            className="flex flex-wrap gap-x-4"
          >
            {KINDS.map((k) => (
              <label key={k} className="flex h-10 items-center gap-2 text-small select-none">
                <Checkbox
                  checked={draft.filter[k]}
                  onCheckedChange={(checked) =>
                    update({ filter: { ...draft.filter, [k]: checked === true } })
                  }
                />
                {t(`instances.form.filter.${k}`)}
              </label>
            ))}
          </div>
        </div>

        <div className="flex flex-col gap-2">
          <Label id={ids.loaderLabel}>{t("instances.form.loader")}</Label>
          <Segments
            value={draft.loader}
            options={loaders}
            onChange={(v) => update({ loader: v, loaderVersion: null })}
            labelledBy={ids.loaderLabel}
            className="flex flex-wrap gap-2"
          />
          {kindsError && (
            <InlineError
              id={ids.loaderKinds}
              text={t("instances.form.loaderKindsFailed")}
              onRetry={loadKinds}
            />
          )}
        </div>

        {draft.loader !== "none" && (
          <div className="flex flex-col gap-2">
            <Label id={ids.loaderVersionLabel}>{t("instances.form.loaderVersion")}</Label>
            {ready && loaderVersion ? (
              <Select<string>
                // Its own instance: the loading select below is uncontrolled.
                key={`ready-${key}`}
                items={ready.versions.map((v) => ({ value: v.id, label: v.id }))}
                value={loaderVersion}
                onValueChange={(v) => {
                  if (typeof v === "string") update({ loaderVersion: v });
                }}
              >
                <SelectTrigger
                  id={ids.loaderVersion}
                  aria-labelledby={`${ids.loaderVersionLabel} ${ids.loaderVersion}`}
                >
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {ready.versions.map((v) => (
                    <SelectItem key={v.id} value={v.id}>
                      <SelectItemText className="min-w-0 truncate tabular-nums">
                        {v.id}
                      </SelectItemText>
                      {v.id === ready.recommended ? (
                        <RecommendedBadge>{t("instances.form.recommended")}</RecommendedBadge>
                      ) : !v.stable ? (
                        <Badge>{t("instances.form.unstable")}</Badge>
                      ) : null}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            ) : noBuilds ? (
              <div id={ids.loaderNote} className="flex items-start gap-2 text-small">
                <TriangleAlertIcon
                  className="mt-0.5 size-4 shrink-0 text-warning"
                  aria-hidden="true"
                />
                <span className="flex flex-col">
                  <span className="text-foreground">{noBuilds.title}</span>
                  <span className="text-muted-foreground">{noBuilds.body}</span>
                </span>
              </div>
            ) : loaderError ? (
              <InlineError
                id={ids.loaderNote}
                text={
                  OFFLINE.includes(loaderError.code)
                    ? t("instances.form.loaderOffline")
                    : t("instances.form.loaderFailed")
                }
                onRetry={() =>
                  key &&
                  game &&
                  draft.loader !== "none" &&
                  fetchLoaderVersions(draft.loader, game, key)
                }
              />
            ) : (
              <Select key="loading" disabled>
                <SelectTrigger
                  id={ids.loaderVersion}
                  aria-labelledby={`${ids.loaderVersionLabel} ${ids.loaderVersion}`}
                >
                  <span className="truncate">{t("instances.form.loaderLoading")}</span>
                </SelectTrigger>
              </Select>
            )}
          </div>
        )}

        <div className="flex flex-col gap-2">
          <Label id={ids.profileLabel}>{t("profile.label")}</Label>
          <Segments
            value={profile}
            options={profiles}
            onChange={(v) => update({ profile: v })}
            labelledBy={ids.profileLabel}
            describedBy={ids.profileHelp}
            className="flex flex-wrap gap-2"
          />
          <p id={ids.profileHelp} className="text-small text-muted-foreground">
            {draft.loader === "none" ? t("profile.needsLoader") : t(`profile.help.${profile}`)}
          </p>
        </div>

        {pairs.length > 0 && (
          <div className="flex flex-col gap-2">
            <span className="text-label">{t("companion.form.label")}</span>
            <label className="flex items-center gap-3 text-body">
              <Switch
                aria-describedby={ids.companionHelp}
                checked={companion}
                disabled={!companionFits}
                onCheckedChange={(on) => update({ companion: on })}
              />
              {t("companion.form.switch")}
            </label>
            <p id={ids.companionHelp} className="text-small text-muted-foreground">
              {companionWhy}
            </p>
          </div>
        )}

        <div ref={nameGroupRef} className="flex flex-col gap-2">
          <Label htmlFor={ids.name}>{t("instances.form.name")}</Label>
          <Input
            ref={nameRef}
            id={ids.name}
            value={name}
            aria-invalid={shownProblem ? true : undefined}
            aria-describedby={ids.nameHelp}
            onChange={(e) => {
              // A pasted line break never becomes part of the name; any other control character
              // (a tab) is refused by the check, as by the backend.
              update({ name: e.target.value.replace(/[\r\n]+/g, ""), nameEdited: true });
            }}
            onBlur={() => {
              if (problem) setValidated(true);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void submit();
              }
            }}
          />
          <p id={ids.nameHelp} className="flex h-5 items-center gap-2 text-small">
            {shownProblem ? (
              <span className="flex min-w-0 items-center gap-2 text-danger">
                <CircleAlertIcon className="size-4 shrink-0" aria-hidden="true" />
                {t(shownProblem)}
              </span>
            ) : (
              <span className="min-w-0 truncate text-muted-foreground">
                {t("instances.form.nameHelp")}
              </span>
            )}
            {count >= COUNTER_FROM && (
              <span className="ml-auto text-muted-foreground tabular-nums">
                {count}/{MAX_NAME}
              </span>
            )}
          </p>
        </div>

        {error && <ErrorPanel error={error} autoFocus onRetry={submit} />}
      </DialogBody>
      <DialogFooter>
        <Button aria-disabled={busy || undefined} onClick={() => !busy && onCancel()}>
          {t("common.cancel")}
        </Button>
        <Button
          variant="primary"
          aria-disabled={blockedBy || busy ? true : undefined}
          aria-describedby={blockedBy ?? undefined}
          className="aria-disabled:border-border aria-disabled:bg-hover aria-disabled:text-text-disabled aria-disabled:hover:bg-hover aria-disabled:active:bg-hover"
          onClick={() => void submit()}
        >
          {busy && <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />}
          {busy ? t("instances.form.creating") : t("instances.create")}
        </Button>
      </DialogFooter>
    </>
  );
}

/** For `React.lazy`: the dialog loads as its own chunk. */
export default CreateInstanceDialog;
