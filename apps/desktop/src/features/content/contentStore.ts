import { toast } from "sonner";
import { create } from "zustand";
import i18n from "@/i18n";
import type { CategoryDto } from "@/ipc/bindings/CategoryDto";
import type { ContentEvent } from "@/ipc/bindings/ContentEvent";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstalledItemDto } from "@/ipc/bindings/InstalledItemDto";
import type { ProjectHitDto } from "@/ipc/bindings/ProjectHitDto";
import type { UpdateCandidateDto } from "@/ipc/bindings/UpdateCandidateDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import type { Resource } from "@/stores/app";

/** The platforms one searches; `pack` only appears in the installed list. */
export type Platform = "modrinth" | "curseForge";
export type Tab = "installed" | "discover";

/** Hits asked for at a time (DESIGN.md 11.13). */
export const PAGE = 20;

export interface Search {
  /** The instance, platform, text and category this result answers. */
  key: string;
  status: "loading" | "ready" | "error" | "unavailable";
  hits: ProjectHitDto[];
  total: number;
  error: ErrorDto | null;
  /** "Load more" is on its way. */
  more: boolean;
}

/** A running content operation of this page, from its click until its channel ends. */
export interface Running {
  /** `null` until `started` arrived. */
  op: number | null;
  phase: "preparing" | "downloading" | "installing";
  /** Files in the download batch. */
  count: number | null;
  /** `content_cancel` answered `false`: the files are being moved, it can no longer stop. */
  cancelRefused: boolean;
}

export const RUNNING: Running = { op: null, phase: "preparing", count: null, cancelRefused: false };

/** The middle events of an install or an update run, onto its progress. */
export function advance(r: Running, e: ContentEvent): Running {
  switch (e.event) {
    case "started":
      return { ...r, op: e.data.op };
    case "downloading":
      return { ...r, phase: "downloading", count: e.data.count };
    case "downloaded":
      return { ...r, phase: "installing", count: null };
    default:
      return r;
  }
}

interface Updates {
  status: "idle" | "checking" | "ready" | "error";
  candidates: UpdateCandidateDto[];
  error: ErrorDto | null;
}

const NO_UPDATES: Updates = { status: "idle", candidates: [], error: null };

interface ContentState {
  /** The instance the view is about; `null` until the view picked one. */
  instance: string | null;
  /**
   * The instance picked in this view's switcher and the app's selection at that moment: the pick
   * holds only while that selection does (an import or another instance played moves it).
   */
  picked: { id: string; under: string | null } | null;
  tab: Tab;
  installed: Resource<InstalledItemDto[]>;
  /** The search text after the debounce. */
  text: string;
  category: string | null;
  platform: Platform;
  searches: Partial<Record<Platform, Search>>;
  categories: Partial<Record<Platform, CategoryDto[]>>;
  updates: Updates;
  updating: Running | null;
  /** The last update run: how many files were updated and which failed. */
  updateResult: { updated: number; failed: { file: string; error: ErrorDto }[] } | null;
  /** Switching or removing failed. */
  actionError: ErrorDto | null;
  /** Files whose switch is on its way. */
  toggling: string[];
  setInstance: (id: string | null) => void;
  pick: (id: string, under: string | null) => void;
  setTab: (tab: Tab) => void;
  setText: (text: string) => void;
  setCategory: (category: string | null) => void;
  setPlatform: (platform: Platform) => void;
  loadInstalled: () => Promise<void>;
  search: () => Promise<void>;
  loadMore: () => Promise<void>;
  loadCategories: (platform: Platform) => Promise<void>;
  setEnabled: (file: string, enabled: boolean) => Promise<void>;
  checkUpdates: () => Promise<void>;
  applyUpdates: () => Promise<void>;
  cancelUpdates: () => Promise<void>;
  dismissActionError: () => void;
  dismissUpdateResult: () => void;
}

// The newest request per resource: an answer counts only if no newer one was made after it.
const requests = new Map<string, number>();
function latest(key: string): () => boolean {
  const mine = (requests.get(key) ?? 0) + 1;
  requests.set(key, mine);
  return () => requests.get(key) === mine;
}
// Counts update runs; a run's events count only while it is the current one.
let runs = 0;
// A cancel request is on its way.
let cancelling = false;

const keyOf = (s: Pick<ContentState, "instance" | "platform" | "text" | "category">) =>
  JSON.stringify([s.instance, s.platform, s.text, s.category]);

export const useContent = create<ContentState>()((set, get) => ({
  instance: null,
  picked: null,
  tab: "installed",
  installed: { status: "idle" },
  text: "",
  category: null,
  platform: "modrinth",
  searches: {},
  categories: {},
  updates: NO_UPDATES,
  updating: null,
  updateResult: null,
  actionError: null,
  toggling: [],

  setInstance: (id) => {
    if (id === get().instance) return;
    // Everything below belongs to one instance.
    set({
      instance: id,
      installed: { status: "idle" },
      searches: {},
      updates: NO_UPDATES,
      updateResult: null,
      actionError: null,
      category: null,
    });
  },
  pick: (id, under) => {
    set({ picked: { id, under } });
    get().setInstance(id);
  },
  setTab: (tab) => set({ tab }),
  setText: (text) => set({ text }),
  setCategory: (category) => set({ category }),
  setPlatform: (platform) => set({ platform, category: null }),

  loadInstalled: async () => {
    const id = get().instance;
    if (!id) return;
    const current = latest("installed");
    set((s) => ({ installed: s.installed.data ? s.installed : { status: "loading" } }));
    try {
      const data = await api.contentList(id);
      if (current() && get().instance === id) set({ installed: { status: "ready", data } });
    } catch (e) {
      if (current() && get().instance === id)
        set((s) => ({ installed: { ...s.installed, status: "error", error: errorOf(e) } }));
    }
  },

  search: async () => {
    const s = get();
    const id = s.instance;
    if (!id) return;
    const platform = s.platform;
    const key = keyOf(s);
    const current = latest(`search-${platform}`);
    set((st) => ({
      searches: {
        ...st.searches,
        [platform]: { key, status: "loading", hits: [], total: 0, error: null, more: false },
      },
    }));
    try {
      const answer = await api.contentSearch(id, platform, {
        text: s.text,
        category: s.category,
        offset: 0,
        limit: PAGE,
      });
      if (!current()) return;
      const next: Search =
        answer.kind === "unavailable"
          ? { key, status: "unavailable", hits: [], total: 0, error: null, more: false }
          : {
              key,
              status: "ready",
              hits: answer.page.hits,
              total: answer.page.total,
              error: null,
              more: false,
            };
      set((st) => ({ searches: { ...st.searches, [platform]: next } }));
    } catch (e) {
      if (!current()) return;
      set((st) => ({
        searches: {
          ...st.searches,
          [platform]: { key, status: "error", hits: [], total: 0, error: errorOf(e), more: false },
        },
      }));
    }
  },

  loadMore: async () => {
    const s = get();
    const platform = s.platform;
    const shown = s.searches[platform];
    if (!s.instance || !shown || shown.status !== "ready" || shown.more) return;
    if (shown.hits.length >= shown.total) return;
    const current = latest(`search-${platform}`);
    const update = (patch: Partial<Search>) =>
      set((st) => {
        const now = st.searches[platform];
        return now?.key === shown.key
          ? { searches: { ...st.searches, [platform]: { ...now, ...patch } } }
          : {};
      });
    update({ more: true, error: null });
    try {
      const answer = await api.contentSearch(s.instance, platform, {
        text: s.text,
        category: s.category,
        offset: shown.hits.length,
        limit: PAGE,
      });
      if (!current() || answer.kind !== "results") return update({ more: false });
      // A hit can move between pages while the list is read: each project shows once.
      const seen = new Set(shown.hits.map((h) => h.id));
      update({
        more: false,
        hits: [...shown.hits, ...answer.page.hits.filter((h) => !seen.has(h.id))],
        total: answer.page.total,
      });
    } catch (e) {
      if (current()) update({ more: false, error: errorOf(e) });
    }
  },

  loadCategories: async (platform) => {
    if (get().categories[platform]) return;
    try {
      const list = await api.contentCategories(platform);
      set((s) => ({ categories: { ...s.categories, [platform]: list } }));
    } catch {
      // Without categories the filter offers only "All categories"; the search still works.
    }
  },

  setEnabled: async (file, enabled) => {
    const id = get().instance;
    if (!id || get().toggling.includes(file)) return;
    set((s) => ({ toggling: [...s.toggling, file], actionError: null }));
    try {
      await api.contentSetEnabled(id, file, enabled);
    } catch (e) {
      set({ actionError: errorOf(e) });
    } finally {
      await get().loadInstalled();
      set((s) => ({ toggling: s.toggling.filter((f) => f !== file) }));
    }
  },

  checkUpdates: async () => {
    const id = get().instance;
    if (!id || get().updates.status === "checking" || get().updating) return;
    set({ updates: { status: "checking", candidates: [], error: null }, updateResult: null });
    try {
      const candidates = await api.contentUpdatesCheck(id);
      if (get().instance === id) set({ updates: { status: "ready", candidates, error: null } });
    } catch (e) {
      if (get().instance === id)
        set({ updates: { status: "error", candidates: [], error: errorOf(e) } });
    }
  },

  applyUpdates: async () => {
    const s = get();
    const id = s.instance;
    const names = s.updates.candidates.map((c) => c.fileName);
    if (!id || s.updating || names.length === 0) return;
    runs += 1;
    const run = runs;
    set({ updating: RUNNING, updateResult: null, actionError: null });
    const mine = () => runs === run && get().updating !== null;
    try {
      await api.contentUpdatesApply(id, names, (e) => {
        if (!mine()) return;
        if (e.event === "updated") {
          const failed = e.data.results
            .filter((r) => r.error !== null)
            .map((r) => ({ file: r.fileName, error: r.error! }));
          const updated = e.data.results.length - failed.length;
          set({ updating: null, updates: NO_UPDATES, updateResult: { updated, failed } });
          if (updated > 0) toast(i18n.t("content.updates.done", { count: updated }));
          void get().loadInstalled();
        } else if (e.event === "failed") {
          set({ updating: null, actionError: e.data.error });
          void get().loadInstalled();
        } else if (e.event === "cancelled") {
          set({ updating: null });
          void get().loadInstalled();
        } else {
          set((st) => ({ updating: st.updating && advance(st.updating, e) }));
        }
      });
    } catch (e) {
      // Refused before anything started (busy, the game runs): no event follows.
      if (runs === run) set({ updating: null, actionError: errorOf(e) });
    }
  },

  cancelUpdates: async () => {
    const op = get().updating?.op;
    if (cancelling || op === null || op === undefined) return;
    cancelling = true;
    try {
      if (!(await api.contentCancel(op)))
        set((s) => ({ updating: s.updating && { ...s.updating, cancelRefused: true } }));
    } catch (e) {
      set({ actionError: errorOf(e) });
    } finally {
      cancelling = false;
    }
  },

  dismissActionError: () => set({ actionError: null }),
  dismissUpdateResult: () => set({ updateResult: null }),
}));
