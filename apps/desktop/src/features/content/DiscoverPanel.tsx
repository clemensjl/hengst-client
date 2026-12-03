import { InfoIcon, LoaderCircleIcon, PackageIcon, SearchIcon } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Delayed } from "@/components/Delayed";
import { Segments } from "@/components/Segments";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectItemText,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import { loaderText } from "@/features/instances/format";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { ProjectHitDto } from "@/ipc/bindings/ProjectHitDto";
import { isolate, stripBidi } from "@/lib/bidi";
import { useContent, type Platform } from "./contentStore";
import { LOCK_REASON_ID, type Lock } from "./format";
import { InstallPlanDialog } from "./InstallPlanDialog";

/** DESIGN.md 11.13: typing searches 300 ms after the last key; Enter at once. */
export const DEBOUNCE_MS = 300;
const ALL = "__all__";

function HitRow({
  hit,
  lock,
  onInstall,
}: {
  hit: ProjectHitDto;
  lock: Lock | null;
  onInstall: (hit: ProjectHitDto, from: HTMLElement) => void;
}) {
  const { t } = useTranslation();
  // Every text from the platform is a plain text node (no markup, no links), isolated.
  return (
    <li className="grid grid-cols-[40px_minmax(0,1fr)_auto] items-start gap-4 px-3 py-3">
      {/* No images from the network (CSP): one neutral mark for every project. */}
      <span
        aria-hidden="true"
        className="flex size-10 items-center justify-center rounded-md bg-hover text-muted-foreground"
      >
        <PackageIcon className="size-[18px]" />
      </span>
      <span className="flex min-w-0 flex-col">
        <bdi className="text-body [overflow-wrap:anywhere]">{stripBidi(hit.title)}</bdi>
        <span className="flex flex-wrap gap-x-4 text-caption text-muted-foreground">
          <span className="[overflow-wrap:anywhere]">
            {t("content.results.by", { author: isolate(hit.author) })}
          </span>
          <span className="tabular-nums">
            {t("content.results.downloads", { count: hit.downloads })}
          </span>
        </span>
        <bdi className="mt-1 line-clamp-2 max-w-[72ch] text-small text-muted-foreground [overflow-wrap:anywhere]">
          {stripBidi(hit.summary)}
        </bdi>
      </span>
      <Button
        aria-label={t("content.results.installFor", { name: stripBidi(hit.title) })}
        aria-disabled={lock !== null || undefined}
        aria-describedby={lock ? LOCK_REASON_ID : undefined}
        onClick={(e) => lock === null && onInstall(hit, e.currentTarget)}
      >
        {t("content.results.install")}
      </Button>
    </li>
  );
}

/** DESIGN.md 11.13 "Discover". */
export function DiscoverPanel({ instance, lock }: { instance: InstanceDto; lock: Lock | null }) {
  const { t } = useTranslation();
  const ids = { search: useId(), platform: useId(), category: useId() };
  const text = useContent((s) => s.text);
  const setText = useContent((s) => s.setText);
  const platform = useContent((s) => s.platform);
  const setPlatform = useContent((s) => s.setPlatform);
  const category = useContent((s) => s.category);
  const setCategory = useContent((s) => s.setCategory);
  const categories = useContent((s) => s.categories[platform]);
  const loadCategories = useContent((s) => s.loadCategories);
  const shown = useContent((s) => s.searches[platform]);
  const search = useContent((s) => s.search);
  const loadMore = useContent((s) => s.loadMore);
  const [draft, setDraft] = useState(text);
  const [planning, setPlanning] = useState<{ hit: ProjectHitDto; from: HTMLElement } | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);

  useEffect(() => () => clearTimeout(timer.current), []);
  useEffect(() => {
    void loadCategories(platform);
  }, [platform, loadCategories]);
  // One request per settled query: the store's key says whether the shown result answers it.
  const key = JSON.stringify([instance.id, platform, text, category]);
  useEffect(() => {
    if (shown?.key !== key) void search();
  }, [key, shown?.key, search]);

  const onType = (value: string) => {
    // A line break pasted into the field is a space; the backend takes at most 200 characters.
    const clean = value.replace(/[\r\n]+/g, " ").slice(0, 200);
    setDraft(clean);
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setText(clean.trim()), DEBOUNCE_MS);
  };
  const now = () => {
    clearTimeout(timer.current);
    if (draft.trim() !== text) setText(draft.trim());
    else void search();
  };

  const results = (() => {
    if (!shown || shown.status === "loading") {
      return (
        <Delayed>
          <div aria-busy="true" className="flex flex-col gap-4">
            {[0, 1, 2].map((i) => (
              <div key={i} className="grid grid-cols-[40px_minmax(0,1fr)] gap-4 px-3">
                <Skeleton className="size-10" />
                <span className="flex flex-col gap-2">
                  <Skeleton className="h-5 w-2/5" />
                  <Skeleton className="h-5 w-3/5" />
                </span>
              </div>
            ))}
          </div>
        </Delayed>
      );
    }
    if (shown.status === "unavailable") {
      return (
        <div className="flex max-w-120 items-start gap-3">
          <InfoIcon
            className="mt-1 size-[18px] shrink-0 text-muted-foreground"
            aria-hidden="true"
          />
          <div className="flex flex-col">
            <h2 className="text-heading">{t("content.unavailable.title")}</h2>
            <p className="text-small text-muted-foreground">{t("content.unavailable.body")}</p>
          </div>
        </div>
      );
    }
    if (shown.status === "error" && shown.error) {
      return <ErrorPanel error={shown.error} onRetry={search} />;
    }
    if (shown.hits.length === 0) {
      return (
        <p className="text-body [overflow-wrap:anywhere]">
          {text
            ? t("content.results.empty", { query: isolate(text) })
            : t("content.results.emptyAll")}
        </p>
      );
    }
    return (
      <div className="flex flex-col gap-4">
        <ul aria-label={t("content.results.list")} className="flex flex-col">
          {shown.hits.map((h) => (
            <HitRow
              key={h.id}
              hit={h}
              lock={lock}
              onInstall={(hit, from) => setPlanning({ hit, from })}
            />
          ))}
        </ul>
        <div className="flex flex-wrap items-center gap-4">
          <span className="text-caption text-muted-foreground tabular-nums">
            {t("content.results.shown", { shown: shown.hits.length, total: shown.total })}
          </span>
          {shown.hits.length < shown.total && (
            <Button aria-disabled={shown.more || undefined} onClick={() => void loadMore()}>
              {shown.more ? (
                <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />
              ) : null}
              {shown.more ? t("content.results.loadingMore") : t("content.results.more")}
            </Button>
          )}
        </div>
        {shown.error && <ErrorPanel error={shown.error} onRetry={loadMore} />}
      </div>
    );
  })();

  return (
    <div className="flex flex-col gap-4">
      <p className="text-small text-muted-foreground">
        {t("content.discover.for", { game: instance.game, loader: loaderText(instance, t) })}
      </p>
      <div className="flex flex-wrap items-end gap-4">
        <div className="flex flex-col gap-2">
          <span id={ids.platform} className="text-label">
            {t("content.platform.label")}
          </span>
          <Segments<Platform>
            value={platform}
            onChange={setPlatform}
            labelledBy={ids.platform}
            className="flex flex-wrap gap-2"
            options={[
              { value: "modrinth", label: "Modrinth" },
              { value: "curseForge", label: "CurseForge" },
            ]}
          />
        </div>
        <div className="flex w-80 max-w-full flex-col gap-2">
          <label htmlFor={ids.search} className="text-label">
            {t("content.search.label")}
          </label>
          <div className="relative">
            <SearchIcon
              className="pointer-events-none absolute top-3 left-3 size-4 text-muted-foreground"
              aria-hidden="true"
            />
            <Input
              id={ids.search}
              type="search"
              className="pl-9"
              maxLength={200}
              value={draft}
              onChange={(e) => onType(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  now();
                }
              }}
            />
          </div>
        </div>
        {(categories?.length ?? 0) > 0 && (
          <div className="flex w-60 max-w-full flex-col gap-2">
            <span id={ids.category} className="text-label">
              {t("content.category.label")}
            </span>
            <Select<string>
              items={[
                { value: ALL, label: t("content.category.all") },
                ...(categories ?? []).map((c) => ({ value: c.id, label: isolate(c.name) })),
              ]}
              value={category ?? ALL}
              onValueChange={(v) => setCategory(v === ALL || v === null ? null : v)}
            >
              <SelectTrigger aria-labelledby={ids.category}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value={ALL}>
                  <SelectItemText>{t("content.category.all")}</SelectItemText>
                </SelectItem>
                {(categories ?? []).map((c) => (
                  <SelectItem key={c.id} value={c.id}>
                    <SelectItemText className="min-w-0 truncate">
                      <bdi>{stripBidi(c.name)}</bdi>
                    </SelectItemText>
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
        )}
      </div>
      {/* Mounted before its text: "Searching…" is announced, the list is not read out. */}
      <p role="status" className="sr-only">
        {shown?.status === "loading" ? t("content.results.loading") : ""}
      </p>
      {results}
      {planning && (
        <InstallPlanDialog
          key={planning.hit.id}
          instance={instance}
          hit={planning.hit}
          lock={lock}
          returnTo={planning.from}
          onClosed={() => setPlanning(null)}
        />
      )}
    </div>
  );
}
