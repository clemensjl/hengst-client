// Test helper: a fake backend for the content and pack commands (and the instance list the views
// need), on top of `mockIPC`. It records every call, keeps the installed list that switching and
// removing change, hands out the channels of installs, updates and imports so a test can play
// their events, and lets a test decide what each command answers.
import { mockIPC } from "@tauri-apps/api/mocks";
import type { BenchEvent } from "@/ipc/bindings/BenchEvent";
import type { BenchOfferDto } from "@/ipc/bindings/BenchOfferDto";
import type { CategoryDto } from "@/ipc/bindings/CategoryDto";
import type { CompanionPlanDto } from "@/ipc/bindings/CompanionPlanDto";
import type { CompanionStatusDto } from "@/ipc/bindings/CompanionStatusDto";
import type { ContentEvent } from "@/ipc/bindings/ContentEvent";
import type { ContentVersionDto } from "@/ipc/bindings/ContentVersionDto";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { ImportChoice } from "@/ipc/bindings/ImportChoice";
import type { ImportEvent } from "@/ipc/bindings/ImportEvent";
import type { ImportPreviewDto } from "@/ipc/bindings/ImportPreviewDto";
import type { ImportSourceDto } from "@/ipc/bindings/ImportSourceDto";
import type { LoaderRequestDto } from "@/ipc/bindings/LoaderRequestDto";
import type { LoaderVersionsDto } from "@/ipc/bindings/LoaderVersionsDto";
import type { InstallPlanDto } from "@/ipc/bindings/InstallPlanDto";
import type { InstalledItemDto } from "@/ipc/bindings/InstalledItemDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { PackChoice } from "@/ipc/bindings/PackChoice";
import type { PackEvent } from "@/ipc/bindings/PackEvent";
import type { PackPreviewDto } from "@/ipc/bindings/PackPreviewDto";
import type { ProfileIdDto } from "@/ipc/bindings/ProfileIdDto";
import type { ProfilePlanDto } from "@/ipc/bindings/ProfilePlanDto";
import type { ProfilesDto } from "@/ipc/bindings/ProfilesDto";
import type { ProjectHitDto } from "@/ipc/bindings/ProjectHitDto";
import type { SearchResultDto } from "@/ipc/bindings/SearchResultDto";
import type { UpdateCandidateDto } from "@/ipc/bindings/UpdateCandidateDto";
import { companionPlanFor, instance, LOADERS, MANIFEST } from "./instancesBackend";

export { companionPlanFor, deferred, err, instance } from "./instancesBackend";

export const fabric = (id: string, extra: Partial<InstanceDto> = {}): InstanceDto =>
  instance(id, {
    loader: { kind: "fabric", displayName: "Fabric", version: "0.17.3" },
    ...extra,
  });

export const hit = (id: string, title: string, extra: Partial<ProjectHitDto> = {}) =>
  ({
    provider: "modrinth",
    id,
    slug: id.toLowerCase(),
    title,
    summary: `${title} summary`,
    author: "Mira_K",
    downloads: 1234,
    categories: ["optimization"],
    ...extra,
  }) satisfies ProjectHitDto;

export const item = (
  fileName: string,
  extra: Partial<InstalledItemDto> = {},
): InstalledItemDto => ({
  fileName,
  enabled: true,
  origin: "platform",
  provider: "modrinth",
  missing: false,
  title: fileName.replace(/\.jar$/, ""),
  projectId: "p",
  versionId: "v",
  explicit: true,
  ...extra,
});

export const version = (id: string, extra: Partial<ContentVersionDto> = {}): ContentVersionDto => ({
  provider: "modrinth",
  projectId: "P1",
  id,
  name: `Version ${id}`,
  fileName: `${id}.jar`,
  size: 2048,
  published: "2026-01-01T00:00:00Z",
  blocked: false,
  ...extra,
});

export const preview = (extra: Partial<PackPreviewDto> = {}): PackPreviewDto => ({
  previewId: "pv1",
  name: "Test Pack",
  versionId: "1.0.0",
  game: "1.21.11",
  loader: { kind: "fabric", displayName: "Fabric", version: "0.16.10" },
  fileCount: 3,
  totalBytes: 5 * 1024 * 1024,
  optionalFiles: [],
  skippedServerOnly: [],
  overrideJars: [],
  ...extra,
});

export const source = (extra: Partial<ImportSourceDto> = {}): ImportSourceDto => ({
  sourceId: "src1",
  format: "prism",
  folderName: "Prism World",
  profiles: [],
  ...extra,
});

export const importPreview = (extra: Partial<ImportPreviewDto> = {}): ImportPreviewDto => ({
  previewId: "ip1",
  format: "prism",
  name: "Prism World",
  game: "1.21.11",
  loader: { kind: "fabric", displayName: "Fabric", version: "0.17.3" },
  memoryMb: 4096,
  gameDir: "C:\\Games\\Prism\\instances\\Prism World\\minecraft",
  files: 2,
  bytes: 3 * 1024 * 1024,
  skipped: [],
  dropped: [],
  ...extra,
});

/** The arguments of one `import_preview`. */
export interface PreviewArgs {
  sourceId: string;
  profile: string | null;
  game: string | null;
  loader: LoaderRequestDto | null;
}

interface Channel<E> {
  onmessage?: (e: E) => void;
}

export interface Call {
  cmd: string;
  args: Record<string, unknown>;
}

export function contentBackend(instances: InstanceDto[] = [fabric("mods", { selected: true })]) {
  const calls: Call[] = [];
  const installs: Channel<ContentEvent>[] = [];
  const updates: Channel<ContentEvent>[] = [];
  const imports: Channel<PackEvent>[] = [];
  const benches: Channel<BenchEvent>[] = [];
  const launcherImports: Channel<ImportEvent>[] = [];
  let nextOp = 1;
  const b = {
    calls,
    instances,
    installed: [] as InstalledItemDto[],
    listFails: null as ErrorDto | null,
    /** What `content_search` answers per provider; a function gets the query. */
    search: (
      provider: string,
      query: { text: string; offset: number },
    ): SearchResultDto | Promise<SearchResultDto> =>
      provider === "curseForge"
        ? { kind: "unavailable" }
        : {
            kind: "results",
            page: {
              hits: query.text === "none" ? [] : [hit("P1", "Sodium"), hit("P2", "Lithium")],
              total: query.text === "none" ? 0 : 2,
              offset: query.offset,
            },
          },
    searchFails: null as ErrorDto | null,
    categories: [{ id: "optimization", name: "Optimization" }] as CategoryDto[],
    versions: [version("V2"), version("V1", { name: "Version V1 (old)" })] as ContentVersionDto[],
    versionsFails: null as ErrorDto | null,
    plan: (v: string): InstallPlanDto => ({
      planId: `plan-${v}`,
      instance: "mods",
      totalBytes: 3072,
      files: [
        {
          provider: "modrinth",
          projectId: "P1",
          versionId: v,
          title: "Sodium",
          versionName: `Version ${v}`,
          fileName: `${v}.jar`,
          size: 2048,
          explicit: true,
          requires: ["P9"],
        },
        {
          provider: "modrinth",
          projectId: "P9",
          versionId: "D1",
          title: "Fabric API",
          versionName: "0.100",
          fileName: "fabric-api.jar",
          size: 1024,
          explicit: false,
          requires: [],
        },
      ],
    }),
    planFails: null as ErrorDto | null,
    installFails: null as ErrorDto | null,
    setEnabledFails: null as ErrorDto | null,
    removeFails: null as ErrorDto | null,
    dependents: [] as string[],
    candidates: [] as UpdateCandidateDto[],
    checkFails: null as ErrorDto | null,
    cancelAnswer: true,
    pack: { kind: "cancelled" } as PackChoice,
    chooseFails: null as ErrorDto | null,
    /** Held until resolved: `pack_choose` answers only then. */
    chooseGate: null as Promise<void> | null,
    packInstallFails: null as ErrorDto | null,
    /** What `profiles_for` answers for an instance. */
    profiles: (_instance: string): ProfilesDto => ({
      range: "1.21.x",
      available: ["vanilla", "balanced", "maxFps"],
      current: null,
    }),
    profilesFails: null as ErrorDto | null,
    /** Held until resolved: `profiles_for` answers only then. */
    profilesGate: null as Promise<void> | null,
    /** What `profile_plan` answers; a thrown `ErrorDto` is a refusal. */
    profilePlan: (instance: string, profile: ProfileIdDto): ProfilePlanDto => ({
      profilePlanId: `pp-${profile}`,
      instance,
      profile,
      range: "1.21.x",
      plans: [{ ...b.plan(`${profile}-V`), planId: `plan-${profile}`, instance }],
      skipped: [],
      prereleases: [],
    }),
    /** Held until resolved: `profile_plan` answers only then. */
    planGate: null as Promise<void> | null,
    recordFails: null as ErrorDto | null,
    /** What `companion_status` answers: unsupported unless a test says otherwise. */
    companionStatus: (_instance: string): CompanionStatusDto => ({ kind: "unsupported" }),
    /** What `companion_plan` answers; a thrown `ErrorDto` is a refusal. */
    companionPlan: (instance: string): CompanionPlanDto => companionPlanFor(instance),
    /** What `bench_offer` answers: not measurable unless a test says otherwise. */
    benchOffer: (_instance: string): BenchOfferDto => ({ kind: "unsupported" }),
    benchStartFails: null as ErrorDto | null,
    /** What `import_choose` answers. */
    folder: { kind: "source", source: source() } as ImportChoice,
    folderFails: null as ErrorDto | null,
    /** Held until resolved: `import_choose` answers only then. */
    folderGate: null as Promise<void> | null,
    /** What `import_preview` answers; a thrown `ErrorDto` is a refusal. */
    importPreview: (_args: PreviewArgs): ImportPreviewDto => importPreview(),
    /** Held until resolved: `import_preview` answers only then. */
    previewGate: null as Promise<void> | null,
    importStartFails: null as ErrorDto | null,
    launcherImport: (n = launcherImports.length - 1) => launcherImports[n],
    gameVersions: MANIFEST,
    loaderVersions: (_kind: string, _game: string): LoaderVersionsDto => ({
      versions: [
        { id: "0.17.3", stable: true },
        { id: "0.17.2", stable: true },
      ],
      recommended: "0.17.3",
    }),
    bench: (n = benches.length - 1) => benches[n],
    count: (cmd: string) => calls.filter((c) => c.cmd === cmd).length,
    of: (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args),
    install: (n = installs.length - 1) => installs[n],
    update: (n = updates.length - 1) => updates[n],
    import: (n = imports.length - 1) => imports[n],
  };
  mockIPC(async (cmd, payload) => {
    const args = (payload ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args });
    switch (cmd) {
      case "instances_list":
        return { instances: b.instances, incomplete: false };
      case "instance_select":
        b.instances = b.instances.map((i) => ({ ...i, selected: i.id === args.id }));
        return;
      case "content_list":
        if (b.listFails) throw b.listFails;
        return b.installed;
      case "content_search":
        if (b.searchFails) throw b.searchFails;
        return b.search(args.provider as string, args.query as { text: string; offset: number });
      case "content_categories":
        return args.provider === "curseForge" ? [] : b.categories;
      case "content_versions":
        if (b.versionsFails) throw b.versionsFails;
        return b.versions;
      case "content_plan_install":
        if (b.planFails) throw b.planFails;
        return b.plan(args.version as string);
      case "content_install": {
        if (b.installFails) throw b.installFails;
        installs.push(args.channel as Channel<ContentEvent>);
        return nextOp++;
      }
      case "content_set_enabled":
        if (b.setEnabledFails) throw b.setEnabledFails;
        b.installed = b.installed.map((i) =>
          i.fileName === args.file ? { ...i, enabled: args.enabled as boolean } : i,
        );
        return;
      case "content_remove":
        if (b.removeFails) throw b.removeFails;
        b.installed = b.installed.filter((i) => !(args.files as string[]).includes(i.fileName));
        return { dependents: b.dependents };
      case "content_updates_check":
        if (b.checkFails) throw b.checkFails;
        return b.candidates;
      case "content_updates_apply":
        updates.push(args.channel as Channel<ContentEvent>);
        return nextOp++;
      case "content_cancel":
      case "pack_cancel":
        return b.cancelAnswer;
      case "pack_choose":
        if (b.chooseGate) await b.chooseGate;
        if (b.chooseFails) throw b.chooseFails;
        return b.pack;
      case "pack_install":
        if (b.packInstallFails) throw b.packInstallFails;
        imports.push(args.channel as Channel<PackEvent>);
        return nextOp++;
      case "pack_discard":
        return true;
      case "profiles_for":
        if (b.profilesGate) await b.profilesGate;
        if (b.profilesFails) throw b.profilesFails;
        return b.profiles(args.instance as string);
      case "profile_plan":
        if (b.planGate) await b.planGate;
        return b.profilePlan(args.instance as string, args.profile as ProfileIdDto);
      case "profile_record":
        if (b.recordFails) throw b.recordFails;
        return;
      case "companion_status":
        return b.companionStatus(args.instance as string);
      case "companion_plan":
        return b.companionPlan(args.instance as string);
      case "bench_offer":
        return b.benchOffer(args.instance as string);
      case "bench_start":
        if (b.benchStartFails) throw b.benchStartFails;
        benches.push(args.channel as Channel<BenchEvent>);
        return nextOp++;
      case "bench_cancel":
        return b.cancelAnswer;
      case "game_versions":
        return b.gameVersions;
      case "loader_kinds":
        return LOADERS;
      case "loader_versions":
        return b.loaderVersions(args.kind as string, args.game as string);
      case "import_choose":
        if (b.folderGate) await b.folderGate;
        if (b.folderFails) throw b.folderFails;
        return b.folder;
      case "import_preview":
        if (b.previewGate) await b.previewGate;
        return b.importPreview(args as unknown as PreviewArgs);
      case "import_start":
        if (b.importStartFails) throw b.importStartFails;
        launcherImports.push(args.channel as Channel<ImportEvent>);
        return nextOp++;
      case "import_cancel":
        return b.cancelAnswer;
      case "import_discard":
        return true;
      default:
        return;
    }
  });
  return b;
}
