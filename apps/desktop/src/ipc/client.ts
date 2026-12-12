import { Channel, invoke } from "@tauri-apps/api/core";
import type { AccountsDto } from "./bindings/AccountsDto";
import type { AppInfo } from "./bindings/AppInfo";
import type { BackupDto } from "./bindings/BackupDto";
import type { BackupEvent } from "./bindings/BackupEvent";
import type { BenchEvent } from "./bindings/BenchEvent";
import type { BenchOfferDto } from "./bindings/BenchOfferDto";
import type { CategoryDto } from "./bindings/CategoryDto";
import type { CompanionOfferDto } from "./bindings/CompanionOfferDto";
import type { CompanionPlanDto } from "./bindings/CompanionPlanDto";
import type { CompanionStatusDto } from "./bindings/CompanionStatusDto";
import type { ContentEvent } from "./bindings/ContentEvent";
import type { ContentQueryDto } from "./bindings/ContentQueryDto";
import type { ContentVersionDto } from "./bindings/ContentVersionDto";
import type { CrashExportResult } from "./bindings/CrashExportResult";
import type { CrashReportDto } from "./bindings/CrashReportDto";
import type { CreateInstanceRequest } from "./bindings/CreateInstanceRequest";
import type { InstallPlanDto } from "./bindings/InstallPlanDto";
import type { InstalledItemDto } from "./bindings/InstalledItemDto";
import type { ProviderDto } from "./bindings/ProviderDto";
import type { RemoveResultDto } from "./bindings/RemoveResultDto";
import type { SearchResultDto } from "./bindings/SearchResultDto";
import type { UpdateCandidateDto } from "./bindings/UpdateCandidateDto";
import type { ErrorDto } from "./bindings/ErrorDto";
import type { GameStateDto } from "./bindings/GameStateDto";
import type { GameVersionsDto } from "./bindings/GameVersionsDto";
import type { GpuStatusDto } from "./bindings/GpuStatusDto";
import type { ImportChoice } from "./bindings/ImportChoice";
import type { ImportEvent } from "./bindings/ImportEvent";
import type { ImportPreviewDto } from "./bindings/ImportPreviewDto";
import type { InstanceDto } from "./bindings/InstanceDto";
import type { InstancesDto } from "./bindings/InstancesDto";
import type { JavaChoice } from "./bindings/JavaChoice";
import type { JavaPhase } from "./bindings/JavaPhase";
import type { Language } from "./bindings/Language";
import type { LoaderInfoDto } from "./bindings/LoaderInfoDto";
import type { LoaderKindDto } from "./bindings/LoaderKindDto";
import type { LoaderRequestDto } from "./bindings/LoaderRequestDto";
import type { LoaderVersionsDto } from "./bindings/LoaderVersionsDto";
import type { LoginEvent } from "./bindings/LoginEvent";
import type { LogBatch } from "./bindings/LogBatch";
import type { LogCopyDto } from "./bindings/LogCopyDto";
import type { LogFilter } from "./bindings/LogFilter";
import type { LogRunDto } from "./bindings/LogRunDto";
import type { LoginMethod } from "./bindings/LoginMethod";
import type { OpenTarget } from "./bindings/OpenTarget";
import type { PackChoice } from "./bindings/PackChoice";
import type { PackEvent } from "./bindings/PackEvent";
import type { PingEvent } from "./bindings/PingEvent";
import type { PlayEvent } from "./bindings/PlayEvent";
import type { ProfileIdDto } from "./bindings/ProfileIdDto";
import type { ProfilePlanDto } from "./bindings/ProfilePlanDto";
import type { ProfilesDto } from "./bindings/ProfilesDto";
import type { RestoredDto } from "./bindings/RestoredDto";
import type { ServerDto } from "./bindings/ServerDto";
import type { SettingsDto } from "./bindings/SettingsDto";
import type { SettingsPatch } from "./bindings/SettingsPatch";
import type { SkinChoice } from "./bindings/SkinChoice";
import type { SkinProfileDto } from "./bindings/SkinProfileDto";
import type { SkinVariantDto } from "./bindings/SkinVariantDto";
import type { StopResult } from "./bindings/StopResult";
import type { UrlTarget } from "./bindings/UrlTarget";
import type { VersionFilter } from "./bindings/VersionFilter";

export class IpcError extends Error {
  constructor(readonly dto: ErrorDto) {
    super(dto.detail || dto.code);
    this.name = "IpcError";
  }
}

function isErrorDto(value: unknown): value is ErrorDto {
  return (
    typeof value === "object" &&
    value !== null &&
    typeof (value as ErrorDto).code === "string" &&
    typeof (value as ErrorDto).params === "object" &&
    typeof (value as ErrorDto).detail === "string"
  );
}

/** The longest detail a non-DTO rejection keeps. */
const DETAIL_LIMIT = 1000;

/**
 * Makes the text of a rejection that did not come from the backend's own errors safe for the
 * "Details" disclosure, as the backend does with its own (`error.rs`): URL query parts, the value
 * of an `Authorization` header and bearer tokens are removed, every absolute Windows path (drive,
 * UNC or `\\?\`) is cut to its last component, and the text is bounded.
 */
function redactDetail(text: string): string {
  const out = text
    .replace(/(https?:\/\/[^\s?)\]"'>]*)\?[^\s)\]"'>]*/g, "$1")
    .replace(/(authorization[:=])[^\n\r;]*/gi, "$1 ***")
    .replace(/(bearer\s+)([^\s;,)"']+)/gi, (all, prefix: string, word: string) =>
      // The word "bearer" in prose ("the bearer of ...") has no token after it.
      word.length >= 16 || /[\d.\-_/+=]/.test(word) ? `${prefix}***` : all,
    );
  const stripped = stripPaths(out);
  return stripped.length > DETAIL_LIMIT ? `${stripped.slice(0, DETAIL_LIMIT - 1)}…` : stripped;
}

/**
 * As `strip_paths` in `error.rs`: a path runs to `: `, a line break, the end of the text, or the
 * quote that opened it when no letter or digit follows that quote (`O'Brien` stays inside).
 */
function stripPaths(text: string): string {
  const start = /(?<![A-Za-z0-9])(?:[A-Za-z]:[\\/]|\\{2,}(?=[^\s"'\\]))/g;
  let out = "";
  let from = 0;
  for (let m = start.exec(text); m; m = start.exec(text)) {
    const i = m.index;
    const before = text[i - 1];
    const opener = before === '"' || before === "'" ? before : null;
    let end = i + m[0].length;
    while (end < text.length) {
      const c = text[end];
      const next = text[end + 1] ?? "";
      if (c === "\n" || c === "\r" || (c === ":" && next === " ")) break;
      if (c === opener && !/[\p{L}\p{N}]/u.test(next)) break;
      end++;
    }
    const last = text.slice(i, end).split(/[\\/]/).filter(Boolean).pop() ?? "";
    out += `${text.slice(from, i)}...\\${last}`;
    from = end;
    start.lastIndex = end;
  }
  return out + text.slice(from);
}

/** Every rejection of `invoke` becomes an `IpcError`; a non-DTO value is wrapped as `internal`. */
export async function guard<T>(call: Promise<T>): Promise<T> {
  try {
    return await call;
  } catch (value) {
    if (isErrorDto(value)) throw new IpcError(value);
    throw new IpcError({
      code: "internal",
      params: {},
      action: null,
      detail: redactDetail(String(value)),
    });
  }
}

/** The backend wants every `Patch` field; a change names only what it changes. */
const KEEP: Pick<SettingsPatch, "language" | "javaOverride"> = {
  language: { op: "keep" },
  javaOverride: { op: "keep" },
};

export const api = {
  appInfo: (): Promise<AppInfo> => guard(invoke<AppInfo>("app_info")),
  gameVersions: (filter: VersionFilter): Promise<GameVersionsDto> =>
    guard(invoke<GameVersionsDto>("game_versions", { filter })),
  /** Opens a fixed page in the browser. The address is chosen in Rust; only the name travels. */
  openUrl: (target: UrlTarget): Promise<void> => guard(invoke<void>("open_url", { target })),
  settingsGet: (): Promise<SettingsDto> => guard(invoke<SettingsDto>("settings_get")),
  settingsUpdate: (change: Partial<SettingsPatch>): Promise<SettingsDto> =>
    guard(invoke<SettingsDto>("settings_update", { patch: { ...KEEP, ...change } })),
  /**
   * Opens the Windows file dialog in Rust; the chosen file is checked and run with `-version`
   * there and saved only if both pass. No path travels from here. `cancelled` when the dialog was
   * closed; `javaInvalid` (`params.reason`) when the file was refused; `busy` while a dialog is open.
   * `onPhase` gets `checking` once a file was picked (while the dialog is open nothing is checked).
   */
  javaChoose: (onPhase: (phase: JavaPhase) => void): Promise<JavaChoice> => {
    const channel = new Channel<JavaPhase>();
    channel.onmessage = onPhase;
    return guard(invoke<JavaChoice>("java_choose", { channel }));
  },
  accountsList: (): Promise<AccountsDto> => guard(invoke<AccountsDto>("accounts_list")),
  /** `id` is the id of an entry of `accountsList`. */
  accountSelect: (id: string): Promise<void> => guard(invoke<void>("account_select", { id })),
  accountRemove: (id: string): Promise<void> => guard(invoke<void>("account_remove", { id })),
  /**
   * Starts a sign-in; `onEvent` gets that sign-in's events and nobody else's. The first event is
   * `started` with the operation id, which can arrive before this resolves. A sign-in that runs
   * is cancelled by a new one. `language` is the language the app shows: it only picks which of
   * the two fixed page texts the browser shows afterwards (the texts stay in Rust).
   */
  loginStart: (
    method: LoginMethod,
    language: Language,
    onEvent: (e: LoginEvent) => void,
  ): Promise<number> => {
    const channel = new Channel<LoginEvent>();
    channel.onmessage = onEvent;
    return guard(invoke<number>("login_start", { method, language, channel }));
  },
  /** `true` if the sign-in was still running; its channel then gets `cancelled`. */
  loginCancel: (op: number): Promise<boolean> => guard(invoke<boolean>("login_cancel", { op })),
  /** Opens the sign-in page again; the address never reaches the web view. */
  loginReopenBrowser: (op: number): Promise<void> =>
    guard(invoke<void>("login_reopen_browser", { op })),
  /** The loaders in the order the choice shows them, with their display names. */
  loaderKinds: (): Promise<LoaderInfoDto[]> => guard(invoke<LoaderInfoDto[]>("loader_kinds")),
  /** One request to the loader service; `recommended` is the build the core would pick. */
  loaderVersions: (kind: LoaderKindDto, game: string): Promise<LoaderVersionsDto> =>
    guard(invoke<LoaderVersionsDto>("loader_versions", { kind, game })),
  /** The instances, newest played first, and whether every folder could be read. */
  instancesList: (): Promise<InstancesDto> => guard(invoke<InstancesDto>("instances_list")),
  /** Sends slugs and versions only, never a display name. Selects the new instance. */
  instanceCreate: (req: CreateInstanceRequest): Promise<InstanceDto> =>
    guard(invoke<InstanceDto>("instance_create", { req })),
  /** `id` is the id of an entry of `instancesList`. */
  instanceSelect: (id: string): Promise<void> => guard(invoke<void>("instance_select", { id })),
  /** Moves the folder to the Recycle Bin; never deletes for good. */
  instanceDelete: (id: string): Promise<void> => guard(invoke<void>("instance_delete", { id })),
  /** Opens the data folder or the folder of an instance; the path is made in Rust. */
  openLocation: (target: OpenTarget): Promise<void> =>
    guard(invoke<void>("open_location", { target })),
  /**
   * Starts the instance; `onEvent` gets this start's events, `preparing` with the operation id
   * first (it can arrive before this resolves), then progress and one of `started`, `failed`,
   * `cancelled`. Only the id travels: account, Java and arguments are chosen in Rust. Running,
   * stopping and the exit arrive as `gameState` app events. `busy` while a game is prepared or runs.
   */
  play: (instanceId: string, onEvent: (e: PlayEvent) => void): Promise<number> => {
    const channel = new Channel<PlayEvent>();
    channel.onmessage = onEvent;
    return guard(invoke<number>("play", { instanceId, channel }));
  },
  /** `true` if the start was still being prepared; its channel then gets `cancelled`. */
  playCancel: (op: number): Promise<boolean> => guard(invoke<boolean>("play_cancel", { op })),
  /** Asks the game to close; `noWindow` means nothing was sent (offer the force stop). */
  gameStop: (): Promise<StopResult> => guard(invoke<StopResult>("game_stop")),
  /** Ends the game at once; `false` when none runs. */
  gameForceStop: (): Promise<boolean> => guard(invoke<boolean>("game_force_stop")),
  /** The game's state now, as the last `gameState` event carried it. */
  gameState: (): Promise<GameStateDto> => guard(invoke<GameStateDto>("game_state")),
  /** The runs whose log the app holds (the current and the previous one), newest first. */
  logRuns: (): Promise<LogRunDto[]> => guard(invoke<LogRunDto[]>("log_runs")),
  /**
   * Streams the log of `runId` to `onBatch`: what the buffer holds from `sinceSeq` on (0: from the
   * oldest line), then new lines; `dropped` counts lines that left the buffer before they were sent,
   * `end` closes the stream; a long line arrives in parts with one `seq` (append `part` > 0). Each batch with lines is acknowledged here as it arrives (also on a
   * channel a later attach replaced), so the backend sends the next one. A new attach replaces this
   * one; `logDetach` stops it. `invalidInput` (`runId`) when the run's log is not held any more.
   */
  logAttach: (runId: number, sinceSeq: number, onBatch: (b: LogBatch) => void): Promise<void> => {
    const channel = new Channel<LogBatch>();
    channel.onmessage = (b) => {
      if (b.lines.length > 0) void invoke<void>("log_ack", { ack: b.ack }).catch(() => undefined);
      onBatch(b);
    };
    return guard(invoke<void>("log_attach", { runId, sinceSeq, channel }));
  },
  logDetach: (): Promise<void> => guard(invoke<void>("log_detach")),
  /** The held lines that `filter` lets through, redacted, for the clipboard (at most 4 MiB). */
  logCopy: (runId: number, filter: LogFilter): Promise<LogCopyDto> =>
    guard(invoke<LogCopyDto>("log_copy", { runId, filter })),
  /** Quits the app; `false` (and nothing happens) while a game still runs. */
  appQuit: (): Promise<boolean> => guard(invoke<boolean>("app_quit")),
  /**
   * One page of mods from one platform. Game version and loader come from the instance in Rust.
   * `unavailable` when this build cannot reach the platform (CurseForge without a key). Text at
   * most 200 characters, `limit` 1 to 50, `offset` at most 10,000 (`invalidInput` otherwise).
   */
  contentSearch: (
    instance: string,
    provider: ProviderDto,
    query: ContentQueryDto,
  ): Promise<SearchResultDto> =>
    guard(invoke<SearchResultDto>("content_search", { instance, provider, query })),
  /** The mod categories of a platform; empty when it is unavailable. */
  contentCategories: (provider: ProviderDto): Promise<CategoryDto[]> =>
    guard(invoke<CategoryDto[]>("content_categories", { provider })),
  /** The versions of a project (`id` of a search hit) that fit the instance, newest first. */
  contentVersions: (
    instance: string,
    provider: ProviderDto,
    project: string,
  ): Promise<ContentVersionDto[]> =>
    guard(invoke<ContentVersionDto[]>("content_versions", { instance, provider, project })),
  /**
   * What installing a version (`id` from `contentVersions` for the same instance) would add, with
   * its required dependencies. The plan id is valid once, for 15 minutes.
   */
  contentPlanInstall: (
    instance: string,
    provider: ProviderDto,
    version: string,
  ): Promise<InstallPlanDto> =>
    guard(invoke<InstallPlanDto>("content_plan_install", { instance, provider, version })),
  /**
   * Installs a plan; `onEvent` gets `started` with the operation id first (it can arrive before
   * this resolves), then progress and one of `installed`, `failed`, `cancelled`. `busy` while
   * another content operation runs on the instance, `instanceRunning` while its game runs.
   */
  contentInstall: (planId: string, onEvent: (e: ContentEvent) => void): Promise<number> => {
    const channel = new Channel<ContentEvent>();
    channel.onmessage = onEvent;
    return guard(invoke<number>("content_install", { planId, channel }));
  },
  /** The mods folder of the instance: platform files, files added by hand, missing ones. */
  contentList: (instance: string): Promise<InstalledItemDto[]> =>
    guard(invoke<InstalledItemDto[]>("content_list", { instance })),
  /** `file` is the `fileName` of an entry of `contentList`. */
  contentSetEnabled: (instance: string, file: string, enabled: boolean): Promise<void> =>
    guard(invoke<void>("content_set_enabled", { instance, file, enabled })),
  /** Moves listed files to the Recycle Bin; `dependents` names mods that needed one of them. */
  contentRemove: (instance: string, files: string[]): Promise<RemoveResultDto> =>
    guard(invoke<RemoveResultDto>("content_remove", { instance, files })),
  /** Newer versions of the instance's platform files (never of files added by hand). */
  contentUpdatesCheck: (instance: string): Promise<UpdateCandidateDto[]> =>
    guard(invoke<UpdateCandidateDto[]>("content_updates_check", { instance })),
  /**
   * Applies candidates of the last `contentUpdatesCheck` by `fileName`; events as for
   * `contentInstall`, ending with `updated` (the result per file), `failed` or `cancelled`.
   */
  contentUpdatesApply: (
    instance: string,
    fileNames: string[],
    onEvent: (e: ContentEvent) => void,
  ): Promise<number> => {
    const channel = new Channel<ContentEvent>();
    channel.onmessage = onEvent;
    return guard(invoke<number>("content_updates_apply", { instance, fileNames, channel }));
  },
  /** `true` if the operation was running; it ends with `cancelled` unless it was moving files. */
  contentCancel: (op: number): Promise<boolean> => guard(invoke<boolean>("content_cancel", { op })),
  /**
   * "Import modpack": opens the Windows file dialog in Rust and reads the chosen `.mrpack`. No
   * path travels from or to here: the answer is a preview with an id. `cancelled` when the dialog
   * was closed; `busy` while one is open.
   */
  packChoose: (): Promise<PackChoice> => guard(invoke<PackChoice>("pack_choose")),
  /**
   * Imports a preview into a new instance; `includeOptional` is a subset of the preview's
   * `optionalFiles`. `onEvent` gets `started` with the operation id first, then progress and one
   * of `imported`, `failed`, `cancelled`. The preview id works once.
   */
  packInstall: (
    previewId: string,
    includeOptional: string[],
    onEvent: (e: PackEvent) => void,
  ): Promise<number> => {
    const channel = new Channel<PackEvent>();
    channel.onmessage = onEvent;
    return guard(invoke<number>("pack_install", { previewId, includeOptional, channel }));
  },
  /** `true` if the import was running; it ends with `cancelled` and leaves no instance. */
  packCancel: (op: number): Promise<boolean> => guard(invoke<boolean>("pack_cancel", { op })),
  /** Forgets a preview the user did not import. */
  packDiscard: (previewId: string): Promise<boolean> =>
    guard(invoke<boolean>("pack_discard", { previewId })),
  /**
   * Whether "high-performance graphics" is on and how many known Java files carry a preference
   * written by Hengst (`ours`) or by someone else (`foreign`, never changed).
   */
  gpuStatus: (): Promise<GpuStatusDto> => guard(invoke<GpuStatusDto>("gpu_status")),
  /** The profiles the instance can take (`vanilla` always) and the one applied last. */
  profilesFor: (instance: string): Promise<ProfilesDto> =>
    guard(invoke<ProfilesDto>("profiles_for", { instance })),
  /**
   * Resolves a profile without installing anything: install each `plans[i].planId` with
   * `contentInstall`, then call `profileRecord` with `profilePlanId`. `skipped` and
   * `prereleases` are the notes to show.
   */
  profilePlan: (instance: string, profile: ProfileIdDto): Promise<ProfilePlanDto> =>
    guard(invoke<ProfilePlanDto>("profile_plan", { instance, profile })),
  /** Keeps the profile as applied once all its plans were installed in this run. Works once. */
  profileRecord: (profilePlanId: string): Promise<void> =>
    guard(invoke<void>("profile_record", { profilePlanId })),
  /** The game versions and loaders this build has the Hengst mod for (none until its release). */
  companionOffer: (): Promise<CompanionOfferDto> =>
    guard(invoke<CompanionOfferDto>("companion_offer")),
  companionStatus: (instance: string): Promise<CompanionStatusDto> =>
    guard(invoke<CompanionStatusDto>("companion_status", { instance })),
  /**
   * Plans adding the Hengst mod without installing anything: install each `plans[i].planId` in
   * order with `contentInstall`.
   */
  companionPlan: (instance: string): Promise<CompanionPlanDto> =>
    guard(invoke<CompanionPlanDto>("companion_plan", { instance })),
  /** Whether the instance's game version and loader can be measured in this build. */
  benchOffer: (instance: string): Promise<BenchOfferDto> =>
    guard(invoke<BenchOfferDto>("bench_offer", { instance })),
  /**
   * Starts a measurement in the benchmark instances of the instance's game version and loader
   * (`runs` from 1 to 5). Resolves with its id at once; `preparing` arrives first, then one of
   * `finished`, `failed`, `cancelled`.
   */
  benchStart: (
    instance: string,
    profiles: ProfileIdDto[],
    runs: number,
    onEvent: (e: BenchEvent) => void,
  ): Promise<number> => {
    const channel = new Channel<BenchEvent>();
    channel.onmessage = onEvent;
    return guard(invoke<number>("bench_start", { instance, profiles, runs, channel }));
  },
  /** `true` if the measurement was running; its current game ends and it reports `cancelled`. */
  benchCancel: (op: number): Promise<boolean> => guard(invoke<boolean>("bench_cancel", { op })),
  /** The instance's own backups, newest first. No path travels: a backup is its `name`. */
  backupsList: (instance: string): Promise<BackupDto[]> =>
    guard(invoke<BackupDto[]>("backups_list", { instance })),
  /**
   * Backs the instance up; `onEvent` gets `started` with the operation id first (it can arrive
   * before this resolves), then one of `created`, `failed`, `cancelled`. `instanceRunning` while
   * its game runs, `busy` while another operation runs on it.
   */
  backupCreate: (instance: string, onEvent: (e: BackupEvent) => void): Promise<number> => {
    const channel = new Channel<BackupEvent>();
    channel.onmessage = onEvent;
    return guard(invoke<number>("backup_create", { instance, channel }));
  },
  /** `true` if the backup was running; it ends with `cancelled` and leaves no file. */
  backupCancel: (op: number): Promise<boolean> => guard(invoke<boolean>("backup_cancel", { op })),
  /**
   * Replaces the instance with its backup `name` (from `backupsList`); the previous state goes to
   * the Recycle Bin. `otherInstance` only after the user confirmed restoring a backup of an
   * earlier instance (`backupOtherInstance` otherwise).
   */
  backupRestore: (instance: string, name: string, otherInstance: boolean): Promise<RestoredDto> =>
    guard(invoke<RestoredDto>("backup_restore", { instance, name, otherInstance })),
  /** Deletes the backup file `name` for good; the instance is not touched. */
  backupDelete: (instance: string, name: string): Promise<void> =>
    guard(invoke<void>("backup_delete", { instance, name })),
  /** The causes in the instance's newest crash files. No path travels in; sources are file names. */
  crashAnalyze: (instance: string): Promise<CrashReportDto> =>
    guard(invoke<CrashReportDto>("crash_analyze", { instance })),
  /**
   * "Save report…": Rust opens the save dialog, analyzes again and writes the report there. The
   * answer is `saved` or `cancelled`, never the path; `busy` while a save dialog is open.
   */
  crashExport: (instance: string): Promise<CrashExportResult> =>
    guard(invoke<CrashExportResult>("crash_export", { instance })),
  /**
   * "Choose folder…" of the import from another launcher: Rust opens the folder dialog and
   * recognizes the launcher. The answer names the folder by a source id, never by its path;
   * `busy` while a folder dialog is open.
   */
  importChoose: (): Promise<ImportChoice> => guard(invoke<ImportChoice>("import_choose")),
  /**
   * Reads the source and keeps a preview. `profile` only for the official launcher (an id of the
   * source's `profiles`); `game` and `loader` for a plain folder, or for a CurseForge or official
   * folder taken as a plain one. Checked like a new instance (version list, loader builds).
   */
  importPreview: (
    sourceId: string,
    choice: { profile?: string; game?: string; loader?: LoaderRequestDto | null },
  ): Promise<ImportPreviewDto> =>
    guard(
      invoke<ImportPreviewDto>("import_preview", {
        sourceId,
        profile: choice.profile ?? null,
        game: choice.game ?? null,
        loader: choice.loader ?? null,
      }),
    ),
  /**
   * Copies the preview's folder into a new instance; `onEvent` gets `started` with the operation
   * id first, then one of `imported`, `failed`, `cancelled`. A preview works once.
   */
  importStart: (previewId: string, onEvent: (e: ImportEvent) => void): Promise<number> => {
    const channel = new Channel<ImportEvent>();
    channel.onmessage = onEvent;
    return guard(invoke<number>("import_start", { previewId, channel }));
  },
  /** `true` if the import was running; it ends with `cancelled` and leaves no instance. */
  importCancel: (op: number): Promise<boolean> => guard(invoke<boolean>("import_cancel", { op })),
  /** Forgets a chosen folder and its previews. */
  importDiscard: (sourceId: string): Promise<boolean> =>
    guard(invoke<boolean>("import_discard", { sourceId })),
  /** The instance's `servers.dat` in the game's order, without the entries the game hides. */
  serversList: (instance: string): Promise<ServerDto[]> =>
    guard(invoke<ServerDto[]>("servers_list", { instance })),
  /** The launcher's favorites, in the order they were added. */
  serversFavorites: (): Promise<ServerDto[]> => guard(invoke<ServerDto[]>("servers_favorites")),
  /**
   * Pings `addresses` (as the two lists gave them, at most 40; anything else is refused before a
   * connection). `onEvent` gets one `answered` or `failed` per address, then `done`. At most four
   * pings run at once in the whole app.
   */
  serversPing: (
    instance: string,
    addresses: string[],
    onEvent: (e: PingEvent) => void,
  ): Promise<number> => {
    const channel = new Channel<PingEvent>();
    channel.onmessage = onEvent;
    return guard(invoke<number>("servers_ping", { instance, addresses, channel }));
  },
  /** `true` if the round was running; the addresses not yet pinged are left out, then `done`. */
  serversPingCancel: (op: number): Promise<boolean> =>
    guard(invoke<boolean>("servers_ping_cancel", { op })),
  /** Adds a favorite (stored, not contacted); an address already there comes back as it is. */
  serverFavoriteAdd: (name: string, address: string): Promise<ServerDto> =>
    guard(invoke<ServerDto>("server_favorite_add", { name, address })),
  /** Removes a favorite; the instances' own lists stay as they are. */
  serverFavoriteRemove: (address: string): Promise<void> =>
    guard(invoke<void>("server_favorite_remove", { address })),
  /**
   * `play`, joining `address` (from the instance's lists) right after the start; a favorite not
   * yet in the instance's list is added there. `joinUnsupported` for a game version that cannot.
   */
  playJoin: (
    instanceId: string,
    address: string,
    onEvent: (e: PlayEvent) => void,
  ): Promise<number> => {
    const channel = new Channel<PlayEvent>();
    channel.onmessage = onEvent;
    return guard(invoke<number>("play_join", { instanceId, address, channel }));
  },
  /**
   * The skin and capes of a Microsoft account (`accountId` from `accountsList`), with checked
   * textures as `data:` URLs. Not checked against the real service yet.
   */
  skinsProfile: (accountId: string): Promise<SkinProfileDto> =>
    guard(invoke<SkinProfileDto>("skins_profile", { accountId })),
  /** "Choose skin file": the native dialog in Rust, then the core's check; never a path. */
  skinChoose: (): Promise<SkinChoice> => guard(invoke<SkinChoice>("skin_choose")),
  /** Uploads the picked file of `previewId` with the arm model `variant`. */
  skinUpload: (
    accountId: string,
    previewId: string,
    variant: SkinVariantDto,
  ): Promise<SkinProfileDto> =>
    guard(invoke<SkinProfileDto>("skin_upload", { accountId, previewId, variant })),
  /** Back to the game's default skin. */
  skinReset: (accountId: string): Promise<SkinProfileDto> =>
    guard(invoke<SkinProfileDto>("skin_reset", { accountId })),
  /** Shows the cape `capeId` from the profile's list. */
  capeShow: (accountId: string, capeId: string): Promise<SkinProfileDto> =>
    guard(invoke<SkinProfileDto>("cape_show", { accountId, capeId })),
  /** Shows no cape. */
  capeHide: (accountId: string): Promise<SkinProfileDto> =>
    guard(invoke<SkinProfileDto>("cape_hide", { accountId })),
};
