import { useEffect, useId } from "react";
import { useTranslation } from "react-i18next";
import { Delayed } from "@/components/Delayed";
import { Segments } from "@/components/Segments";
import { Button } from "@/components/ui/button";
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
import { effectiveSelection } from "@/features/instances/selection";
import { contentListeners } from "@/ipc/events";
import { isolate, stripBidi } from "@/lib/bidi";
import { useApp } from "@/stores/app";
import { CompanionBar } from "./CompanionBar";
import { useContent, type Tab } from "./contentStore";
import { DiscoverPanel } from "./DiscoverPanel";
import { LOCK_REASON_ID, lockText, useLock } from "./format";
import { InstalledList } from "./InstalledList";
import { ProfileBar } from "./ProfileBar";

/** DESIGN.md 11.13: the mods of one instance, "Installed" and "Discover". */
export function ContentView() {
  const { t } = useTranslation();
  const instances = useApp((s) => s.instances);
  const loadInstances = useApp((s) => s.loadInstances);
  const setView = useApp((s) => s.setView);
  const chosen = useContent((s) => s.instance);
  const setInstance = useContent((s) => s.setInstance);
  const picked = useContent((s) => s.picked);
  const pick = useContent((s) => s.pick);
  const tab = useContent((s) => s.tab);
  const setTab = useContent((s) => s.setTab);
  const loadInstalled = useContent((s) => s.loadInstalled);
  const ids = { instance: useId(), section: useId() };

  useEffect(() => {
    if (instances.status === "idle") void loadInstances();
  }, [instances.status, loadInstances]);

  const list = instances.data;
  const readable = (list ?? []).filter((i) => i.status === "ready");
  const selected = list ? effectiveSelection(list) : null;
  // The instance the view is about: the one picked here while it exists and the app's selection
  // has not moved since, else the app's selection.
  const current =
    (picked?.under === selected ? readable.find((i) => i.id === picked?.id) : undefined) ??
    readable.find((i) => i.id === selected) ??
    null;
  useEffect(() => {
    if (list) setInstance(current?.id ?? null);
  }, [list, current?.id, setInstance]);

  // The backend says the mods changed (this page's own action, or the CLI's): the list follows.
  useEffect(() => {
    const reload = () => {
      if (useContent.getState().installed.status !== "idle") void loadInstalled();
    };
    contentListeners.add(reload);
    return () => {
      contentListeners.delete(reload);
    };
  }, [loadInstalled]);

  const lock = useLock(current?.id ?? null);

  if (!list) {
    if (instances.status === "error" && instances.error) {
      return <ErrorPanel error={instances.error} onRetry={loadInstances} />;
    }
    return (
      <Delayed>
        <div aria-busy="true" className="flex flex-col gap-4">
          <Skeleton className="h-10 w-80" />
          <Skeleton className="h-10 w-60" />
        </div>
      </Delayed>
    );
  }

  if (!current) {
    return (
      <div className="flex max-w-120 flex-col items-start">
        <h2 className="text-heading">{t("content.noInstance.title")}</h2>
        <p className="text-small text-muted-foreground">{t("content.noInstance.body")}</p>
        <Button variant="primary" className="mt-4" onClick={() => setView("instances")}>
          {t("content.noInstance.action")}
        </Button>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-col gap-2">
        <span id={ids.instance} className="text-label">
          {t("content.instance.label")}
        </span>
        <div className="flex flex-wrap items-center gap-4">
          <Select<string>
            items={readable.map((i) => ({ value: i.id, label: isolate(i.name) }))}
            value={current.id}
            onValueChange={(v) => v && pick(v, selected)}
          >
            <SelectTrigger
              aria-labelledby={ids.instance}
              className="w-80 max-w-full"
              data-slot="content-instance"
            >
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {readable.map((i) => (
                <SelectItem key={i.id} value={i.id}>
                  <SelectItemText className="min-w-0 truncate">
                    <bdi>{stripBidi(i.name)}</bdi>
                  </SelectItemText>
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <span className="text-small text-muted-foreground tabular-nums">{current.game}</span>
          <span className="text-small text-muted-foreground">{loaderText(current, t)}</span>
        </div>
        {/* Mounted empty, so the reason is announced when a game starts while the view shows. */}
        <p
          id={LOCK_REASON_ID}
          role="status"
          className="text-small text-muted-foreground [overflow-wrap:anywhere]"
        >
          {lock ? lockText(lock, current.name, t) : ""}
        </p>
      </div>
      {/* The panels load for the store's instance: they wait the one render until it is set. */}
      {chosen !== current.id ? null : current.loader ? (
        <>
          <span id={ids.section} className="sr-only">
            {t("content.section.label")}
          </span>
          <Segments<Tab>
            value={tab}
            onChange={setTab}
            labelledBy={ids.section}
            className="flex flex-wrap gap-2"
            options={[
              { value: "installed", label: t("content.tab.installed") },
              { value: "discover", label: t("content.tab.discover") },
            ]}
          />
          {tab === "installed" ? (
            <div className="flex flex-col gap-4">
              <ProfileBar key={current.id} instance={current} lock={lock} />
              <CompanionBar key={`c-${current.id}`} instance={current} lock={lock} />
              <InstalledList instance={current} lock={lock} />
            </div>
          ) : (
            <DiscoverPanel instance={current} lock={lock} />
          )}
        </>
      ) : (
        <div className="flex max-w-120 flex-col items-start">
          <h2 className="text-heading">{t("content.noLoader.title")}</h2>
          <p className="text-small text-muted-foreground">{t("content.noLoader.body")}</p>
        </div>
      )}
    </div>
  );
}
