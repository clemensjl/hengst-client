import { CircleAlertIcon, LoaderCircleIcon, TriangleAlertIcon } from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { PathText } from "@/components/PathText";
import { Segments, type SegmentOption } from "@/components/Segments";
import { Button } from "@/components/ui/button";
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
import { Label } from "@/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectItemText,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { formatBytes, lockText, useLock } from "@/features/content/format";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import { loaderText } from "@/features/instances/format";
import { filterVersions } from "@/features/instances/versionFilter";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { ImportPreviewDto } from "@/ipc/bindings/ImportPreviewDto";
import type { ImportSkipReasonDto } from "@/ipc/bindings/ImportSkipReasonDto";
import type { ImportSourceDto } from "@/ipc/bindings/ImportSourceDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { LoaderInfoDto } from "@/ipc/bindings/LoaderInfoDto";
import type { LoaderKindDto } from "@/ipc/bindings/LoaderKindDto";
import type { LoaderVersionsDto } from "@/ipc/bindings/LoaderVersionsDto";
import type { VersionFilter } from "@/ipc/bindings/VersionFilter";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate, stripBidi } from "@/lib/bidi";
import { useApp } from "@/stores/app";
import { useImports } from "./importStore";

/** At most this many names of a group show; the rest is counted ("and 12 more"). */
const SHOWN = 50;
const ALL_KINDS: VersionFilter = { release: true, snapshot: true, beta: true, alpha: true };
const REASONS: ImportSkipReasonDto[] = ["excluded", "link", "unsafe", "special"];
/** Refusals of a CurseForge or official folder that naming the version yourself gets around. */
const AS_FOLDER = ["version", "loader", "latestProfile", "unreadable"];

interface LoaderVersions {
  /** `<kind>|<game>`: an answer for another choice is dropped. */
  key: string;
  data?: LoaderVersionsDto;
  error?: ErrorDto;
}

function Names({ names }: { names: string[] }) {
  const { t } = useTranslation();
  const rest = names.length - SHOWN;
  return (
    <ul className="flex flex-col font-mono text-mono text-muted-foreground">
      {names.slice(0, SHOWN).map((n, i) => (
        <li key={i} dir="ltr" className="[overflow-wrap:anywhere] [unicode-bidi:isolate]">
          {stripBidi(n)}
        </li>
      ))}
      {rest > 0 && (
        <li className="font-sans text-small">{t("packs.dialog.more", { count: rest })}</li>
      )}
    </ul>
  );
}

/** Step 2: what the folder brings and what stays behind (DESIGN.md 11.21). */
function Preview({ preview }: { preview: ImportPreviewDto }) {
  const { t, i18n } = useTranslation();
  const facts: [string, string][] = [
    [t("packs.dialog.game"), preview.game],
    [
      t("packs.dialog.loader"),
      preview.loader ? loaderText({ loader: preview.loader }, t) : t("instances.noLoader"),
    ],
    [
      t("packs.launcher.memory"),
      preview.memoryMb === null
        ? t("packs.launcher.memoryDefault")
        : t("packs.launcher.memoryValue", { mb: preview.memoryMb }),
    ],
    [
      t("packs.dialog.files"),
      t("packs.dialog.filesValue", {
        count: preview.files,
        size: formatBytes(preview.bytes, i18n.language),
      }),
    ],
  ];
  const groups = REASONS.map((r) => ({
    reason: r,
    names: preview.skipped.filter((s) => s.reason === r).map((s) => s.path),
  })).filter((g) => g.names.length > 0);
  return (
    <>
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
        <div className="grid grid-cols-[136px_minmax(0,1fr)] gap-4">
          <dt className="text-muted-foreground">{t("packs.launcher.gameDir")}</dt>
          <dd className="min-w-0">
            <PathText path={preview.gameDir} />
          </dd>
        </div>
      </dl>
      {(preview.dropped.length > 0 || groups.length > 0) && (
        <section className="flex flex-col gap-2">
          <h4 className="text-label">{t("packs.launcher.notTaken")}</h4>
          {preview.dropped.length > 0 && (
            <ul className="flex list-disc flex-col pl-5 text-small">
              {preview.dropped.map((d) => (
                <li key={d}>{t(`packs.launcher.dropped.${d}`)}</li>
              ))}
            </ul>
          )}
          {groups.map((g) => (
            <div key={g.reason} className="flex flex-col gap-1">
              <p className="text-small">
                {t(`packs.launcher.skipped.${g.reason}`, { count: g.names.length })}
              </p>
              <Names names={g.names} />
            </div>
          ))}
        </section>
      )}
      <div className="flex items-start gap-2 rounded-lg border bg-surface-raised p-4">
        <TriangleAlertIcon className="mt-1 size-4 shrink-0 text-warning" aria-hidden="true" />
        <p className="text-small">{t("packs.launcher.warning")}</p>
      </div>
      <p className="text-small text-muted-foreground">{t("packs.launcher.copyNote")}</p>
    </>
  );
}

/** DESIGN.md 11.21. Width 560: the folder and how to read it, then the preview and the import. */
export default function LauncherImportDialog() {
  const { t } = useTranslation();
  const lock = useLock(null);
  const ids = {
    reason: useId(),
    profile: useId(),
    profileLabel: useId(),
    version: useId(),
    versionLabel: useId(),
    versionHelp: useId(),
    loaderLabel: useId(),
    loaderVersion: useId(),
    loaderVersionLabel: useId(),
    loaderNote: useId(),
    noProfiles: useId(),
  };
  const [open, setOpen] = useState(true);
  const [source, setSource] = useState<ImportSourceDto | null>(null);
  const [choosing, setChoosing] = useState(false);
  const [chooseError, setChooseError] = useState<ErrorDto | null>(null);
  const [asFolder, setAsFolder] = useState(false);
  const [profile, setProfile] = useState<string | null>(null);
  const [game, setGame] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [versionsOpen, setVersionsOpen] = useState(false);
  const [loader, setLoader] = useState<LoaderKindDto | "none">("none");
  const [loaderVersion, setLoaderVersion] = useState<string | null>(null);
  const [kinds, setKinds] = useState<LoaderInfoDto[] | null>(null);
  const [builds, setBuilds] = useState<LoaderVersions | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [previewError, setPreviewError] = useState<ErrorDto | null>(null);
  const [preview, setPreview] = useState<ImportPreviewDto | null>(null);
  const [running, setRunning] = useState<{ op: number | null } | null>(null);
  const [failure, setFailure] = useState<ErrorDto | null>(null);
  // Guards set before the first await: a double click acts once.
  const guard = useRef({ choosing: false, previewing: false, starting: false, cancelling: false });
  // The import started: its preview is used up, whatever its end.
  const used = useRef(false);
  const imported = useRef(false);
  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const folderMode = source !== null && (source.format === "folder" || asFolder);
  const official = source?.format === "official" && !asFolder;

  // The version list and the loaders, only for a folder whose version the user names.
  const versions = useApp((s) => s.versions);
  const loadVersions = useApp((s) => s.loadVersions);
  useEffect(() => {
    if (!folderMode) return;
    const s = useApp.getState().versions;
    if (s.status !== "ready" && s.status !== "loading") void loadVersions(ALL_KINDS);
    if (kinds === null)
      api.loaderKinds().then(
        (k) => mounted.current && setKinds(k),
        () => mounted.current && setKinds([]),
      );
  }, [folderMode, kinds, loadVersions]);
  const key = folderMode && loader !== "none" && game ? `${loader}|${game}` : null;
  const fetchBuilds = useCallback((kind: LoaderKindDto, forGame: string, k: string) => {
    setBuilds({ key: k });
    api.loaderVersions(kind, forGame).then(
      (data) => mounted.current && setBuilds((cur) => (cur?.key === k ? { key: k, data } : cur)),
      (e: unknown) =>
        mounted.current &&
        setBuilds((cur) => (cur?.key === k ? { key: k, error: errorOf(e) } : cur)),
    );
  }, []);
  useEffect(() => {
    if (key && game && loader !== "none" && builds?.key !== key) fetchBuilds(loader, game, key);
  }, [key, game, loader, builds?.key, fetchBuilds]);
  const current = key && builds?.key === key ? builds : null;
  const ready = current?.data ?? null;
  const build = ready
    ? loaderVersion && ready.versions.some((v) => v.id === loaderVersion)
      ? loaderVersion
      : ready.recommended
    : null;

  // Why "Show preview" cannot be used now: the text that says so (DESIGN.md 10.0).
  let need: string | null = null;
  let needId: string | null = null;
  if (!source) need = t("packs.launcher.need.folder");
  else if (official && source.profiles.length === 0) needId = ids.noProfiles;
  else if (official && !profile) need = t("packs.launcher.need.profile");
  else if (folderMode && !game) need = t("packs.launcher.need.game");
  else if (folderMode && loader !== "none" && !build && current?.error) needId = ids.loaderNote;
  else if (folderMode && loader !== "none" && !build) need = t("packs.launcher.need.loader");
  const blocked = need !== null || needId !== null || lock !== null || previewing || choosing;
  const blockedBy = lock || need ? ids.reason : needId;

  const choose = async () => {
    if (guard.current.choosing || running) return;
    guard.current.choosing = true;
    setChoosing(true);
    setChooseError(null);
    try {
      const answer = await api.importChoose();
      if (!mounted.current || answer.kind !== "source") return;
      // The folder chosen before is forgotten in the backend too.
      if (source) void api.importDiscard(source.sourceId).catch(() => {});
      setSource(answer.source);
      setAsFolder(false);
      setProfile(null);
      setPreviewError(null);
    } catch (e) {
      if (mounted.current) setChooseError(errorOf(e));
    } finally {
      guard.current.choosing = false;
      if (mounted.current) setChoosing(false);
    }
  };

  const showPreview = async () => {
    if (!source || guard.current.previewing) return;
    guard.current.previewing = true;
    setPreviewing(true);
    setPreviewError(null);
    try {
      const p = await api.importPreview(
        source.sourceId,
        folderMode && game
          ? { game, loader: loader === "none" ? null : { kind: loader, version: build } }
          : official && profile
            ? { profile }
            : {},
      );
      if (!mounted.current) return;
      used.current = false;
      setFailure(null);
      setPreview(p);
    } catch (e) {
      if (!mounted.current) return;
      setPreview(null);
      setPreviewError(errorOf(e));
    } finally {
      guard.current.previewing = false;
      if (mounted.current) setPreviewing(false);
    }
  };

  const onImported = async (made: InstanceDto) => {
    // Best effort: the list shows the new row either way.
    await api.instanceSelect(made.id).catch(() => {});
    await useApp.getState().loadInstances();
    useApp.getState().setInstanceFocus({ kind: "row", id: made.id });
  };

  const start = async () => {
    if (!preview || lock || running || used.current || guard.current.starting) return;
    guard.current.starting = true;
    setFailure(null);
    setRunning({ op: null });
    const name = isolate(preview.name);
    try {
      await api.importStart(preview.previewId, (e) => {
        if (!mounted.current) return;
        if (e.event === "started") setRunning({ op: e.data.op });
        else if (e.event === "imported") {
          imported.current = true;
          toast(t("packs.done", { name }));
          void onImported(e.data.instance);
          setOpen(false);
        } else if (e.event === "failed") {
          setRunning(null);
          setFailure(e.data.error);
        } else setOpen(false);
      });
      used.current = true;
    } catch (e) {
      // Refused before it started (the preview is gone or expired, busy): nothing was made.
      if (!mounted.current) return;
      used.current = true;
      setRunning(null);
      setFailure(errorOf(e));
    } finally {
      guard.current.starting = false;
    }
  };

  const cancel = async () => {
    const op = running?.op;
    if (guard.current.cancelling || op === null || op === undefined) return;
    guard.current.cancelling = true;
    try {
      await api.importCancel(op);
    } catch (e) {
      if (mounted.current) setFailure(errorOf(e));
    } finally {
      guard.current.cancelling = false;
    }
  };

  const all = versions.data?.versions ?? [];
  const kindOf = new Map(all.map((v) => [v.id, v.kind]));
  const filteredIds = filterVersions(all, ALL_KINDS, query).map((v) => v.id);
  const loaders: SegmentOption<LoaderKindDto | "none">[] = [
    { value: "none", label: t("instances.noLoader") },
    ...(kinds ?? []).map((k) => ({ value: k.kind, label: k.displayName })),
  ];
  const offerFolder =
    previewError?.code === "importInvalid" &&
    (source?.format === "curseForge" || source?.format === "official") &&
    !asFolder &&
    AS_FOLDER.includes(previewError.params.reason ?? "");
  const done = failure !== null && used.current;

  const sourceStep = (
    <>
      <p className="text-small text-muted-foreground">{t("packs.launcher.intro")}</p>
      <div className="flex flex-col items-start gap-2">
        <Button
          aria-disabled={choosing || lock !== null || undefined}
          onClick={() => !choosing && !lock && void choose()}
        >
          {choosing && <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />}
          {choosing
            ? t("packs.launcher.choosing")
            : source
              ? t("packs.launcher.chooseAgain")
              : t("packs.launcher.choose")}
        </Button>
        {chooseError && <ErrorPanel error={chooseError} autoFocus />}
      </div>
      {source && (
        <dl className="flex flex-col gap-1 text-small">
          <div className="grid grid-cols-[136px_minmax(0,1fr)] gap-4">
            <dt className="text-muted-foreground">{t("packs.launcher.folder")}</dt>
            <dd className="[overflow-wrap:anywhere]">
              <bdi>{stripBidi(source.folderName)}</bdi>
            </dd>
          </div>
          <div className="grid grid-cols-[136px_minmax(0,1fr)] gap-4">
            <dt className="text-muted-foreground">{t("packs.launcher.found")}</dt>
            <dd>{t(`packs.launcher.format.${source.format}`)}</dd>
          </div>
        </dl>
      )}
      {official && source.profiles.length === 0 && (
        <div className="flex flex-wrap items-center gap-x-4">
          <p id={ids.noProfiles} className="text-small text-muted-foreground">
            {t("packs.launcher.noProfiles")}
          </p>
          <Button variant="link" onClick={() => setAsFolder(true)}>
            {t("packs.launcher.asFolder")}
          </Button>
        </div>
      )}
      {official && source.profiles.length > 0 && (
        <div className="flex flex-col gap-2">
          <Label id={ids.profileLabel}>{t("packs.launcher.profile")}</Label>
          <Select<string>
            items={source.profiles.map((p) => ({ value: p.id, label: p.name }))}
            value={profile}
            onValueChange={(v) => {
              if (typeof v === "string") setProfile(v);
            }}
          >
            <SelectTrigger id={ids.profile} aria-labelledby={`${ids.profileLabel} ${ids.profile}`}>
              <SelectValue placeholder={t("packs.launcher.chooseProfile")} />
            </SelectTrigger>
            <SelectContent>
              {source.profiles.map((p) => (
                <SelectItem key={p.id} value={p.id}>
                  <SelectItemText className="min-w-0 truncate">
                    <bdi>{stripBidi(p.name)}</bdi>
                  </SelectItemText>
                  {p.version && (
                    <span className="ml-auto truncate pl-2 text-caption text-muted-foreground tabular-nums">
                      <bdi>{stripBidi(p.version)}</bdi>
                    </span>
                  )}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        </div>
      )}
      {asFolder && (
        <div className="flex flex-wrap items-center gap-x-4">
          <p className="text-small text-muted-foreground">{t("packs.launcher.asFolderNote")}</p>
          <Button variant="link" onClick={() => setAsFolder(false)}>
            {t("packs.launcher.useLauncher")}
          </Button>
        </div>
      )}
      {folderMode && (
        <>
          <div className="flex flex-col gap-2">
            <Label id={ids.versionLabel}>{t("instances.form.version")}</Label>
            <Combobox<string>
              items={filteredIds}
              filteredItems={filteredIds}
              value={game}
              onValueChange={(v) => {
                if (typeof v === "string") {
                  setGame(v);
                  setLoaderVersion(null);
                }
              }}
              inputValue={query}
              onInputValueChange={setQuery}
              open={versionsOpen && versions.data !== undefined}
              onOpenChange={(next) => setVersionsOpen(next && versions.data !== undefined)}
            >
              <ComboboxTrigger
                id={ids.version}
                aria-labelledby={`${ids.versionLabel} ${ids.version}`}
                aria-describedby={ids.versionHelp}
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
                <ComboboxEmpty>
                  <p className="px-3 py-2 text-small text-muted-foreground [overflow-wrap:anywhere]">
                    {t("instances.form.noMatch", { query: query.trim() })}
                  </p>
                </ComboboxEmpty>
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
            <p id={ids.versionHelp} className="text-caption text-muted-foreground">
              {t("packs.launcher.gameHelp")}
            </p>
            {versions.status === "error" && !versions.data && (
              <InlineError
                text={t("errors.versionsFailed")}
                onRetry={() => void loadVersions(ALL_KINDS)}
              />
            )}
          </div>
          <div className="flex flex-col gap-2">
            <Label id={ids.loaderLabel}>{t("instances.form.loader")}</Label>
            <Segments
              value={loader}
              options={loaders}
              onChange={(v) => {
                setLoader(v);
                setLoaderVersion(null);
              }}
              labelledBy={ids.loaderLabel}
              className="flex flex-wrap gap-2"
            />
          </div>
          {loader !== "none" && game && (
            <div className="flex flex-col gap-2">
              <Label id={ids.loaderVersionLabel}>{t("instances.form.loaderVersion")}</Label>
              {ready && build ? (
                <Select<string>
                  key={`ready-${key}`}
                  items={ready.versions.map((v) => ({ value: v.id, label: v.id }))}
                  value={build}
                  onValueChange={(v) => {
                    if (typeof v === "string") setLoaderVersion(v);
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
                        {v.id === ready.recommended && (
                          <span className="ml-auto text-caption text-muted-foreground">
                            {t("instances.form.recommended")}
                          </span>
                        )}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              ) : current?.error ? (
                <InlineError
                  id={ids.loaderNote}
                  text={t("instances.form.loaderFailed")}
                  onRetry={() => key && fetchBuilds(loader, game, key)}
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
        </>
      )}
      {previewError && (
        <ErrorPanel
          error={previewError}
          autoFocus
          extraAction={
            offerFolder
              ? {
                  label: t("packs.launcher.asFolder"),
                  onClick: () => {
                    setAsFolder(true);
                    setPreviewError(null);
                  },
                }
              : undefined
          }
        />
      )}
    </>
  );

  return (
    <Dialog
      open={open}
      onOpenChange={(next, details) => {
        // While the import runs the dialog stays; Cancel stops it.
        if (!next && running) details.cancel();
        else if (!next) setOpen(false);
      }}
      onOpenChangeComplete={(isOpen) => {
        if (isOpen) return;
        // The folder and its previews are forgotten in the backend, whatever happened.
        if (source) void api.importDiscard(source.sourceId).catch(() => {});
        useImports.getState().close();
      }}
    >
      <DialogContent
        className="w-140"
        closeLabel={t("common.close")}
        closeBusyReason={running ? t("packs.dialog.closeBusy") : undefined}
        finalFocus={() =>
          imported.current
            ? false
            : (document.querySelector<HTMLElement>("[data-import-menu]") ?? true)
        }
      >
        <DialogTitle>{t("packs.launcher.title")}</DialogTitle>
        <DialogBody className="flex flex-col gap-4">
          {preview ? <Preview preview={preview} /> : sourceStep}
          {(lock || (!preview && need)) && (
            <p id={ids.reason} className="text-small text-muted-foreground">
              {lock ? lockText(lock, "", t) : need}
            </p>
          )}
          {running && (
            <p role="status" className="flex items-center gap-2 text-small text-muted-foreground">
              <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />
              {t("packs.launcher.copying")}
            </p>
          )}
          {failure && (
            <ErrorPanel
              error={failure}
              autoFocus
              extraAction={
                done
                  ? { label: t("packs.launcher.checkAgain"), onClick: () => void showPreview() }
                  : undefined
              }
            />
          )}
        </DialogBody>
        <DialogFooter>
          {preview && done ? (
            <Button onClick={() => setOpen(false)}>{t("common.close")}</Button>
          ) : preview ? (
            <>
              {!running && (
                <Button variant="ghost" className="mr-auto" onClick={() => setPreview(null)}>
                  {t("packs.launcher.changeSource")}
                </Button>
              )}
              <Button
                aria-disabled={(running !== null && running.op === null) || undefined}
                onClick={() => (running ? void cancel() : setOpen(false))}
              >
                {t("common.cancel")}
              </Button>
              <Button
                variant="primary"
                aria-disabled={lock !== null || running !== null || undefined}
                aria-describedby={lock ? ids.reason : undefined}
                onClick={() => void start()}
              >
                {running && <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />}
                {running ? t("packs.dialog.importing") : t("packs.dialog.import")}
              </Button>
            </>
          ) : (
            <>
              <Button onClick={() => setOpen(false)}>{t("common.cancel")}</Button>
              <Button
                variant="primary"
                aria-disabled={blocked || undefined}
                aria-describedby={blockedBy ?? undefined}
                onClick={() => !blocked && void showPreview()}
              >
                {previewing && <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />}
                {previewing ? t("packs.launcher.reading") : t("packs.launcher.showPreview")}
              </Button>
            </>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

/** An inline error with "Try again" as a link button (DESIGN.md 10.5, 10.11). */
function InlineError({ id, text, onRetry }: { id?: string; text: string; onRetry: () => void }) {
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
