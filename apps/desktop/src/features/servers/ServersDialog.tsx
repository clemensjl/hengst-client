import {
  CircleAlertIcon,
  InfoIcon,
  LoaderCircleIcon,
  RefreshCwIcon,
  ServerIcon,
} from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Delayed } from "@/components/Delayed";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogTitle,
} from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { PingEvent } from "@/ipc/bindings/PingEvent";
import type { ServerDto } from "@/ipc/bindings/ServerDto";
import type { ServerStatusDto } from "@/ipc/bindings/ServerStatusDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate } from "@/lib/bidi";
import { useApp } from "@/stores/app";
import { FavoriteForm } from "./FavoriteForm";
import { RemoveFavorite } from "./RemoveFavorite";
import { LIMITS, plainText, playerCaption } from "./text";

/** Addresses per ping round; the backend refuses more. */
const ROUND = 40;
/** A favicon the dialog shows: a PNG as a data URL, nothing else (the backend checked it too). */
const FAVICON = /^data:image\/png;base64,[A-Za-z0-9+/]+={0,2}$/;

type Group =
  | { status: "loading"; data: ServerDto[] | null }
  | { status: "ready"; data: ServerDto[] }
  | { status: "error"; data: ServerDto[] | null; error: ErrorDto };

type Answer =
  | { kind: "pending" }
  | { kind: "ok"; status: ServerStatusDto }
  | { kind: "failed"; error: ErrorDto };

interface Round {
  op: number | null;
  addresses: string[];
  answered: number;
  cancelled: boolean;
}

/** Favorites first, then the instance's list: each usable address once. */
function queue(favorites: ServerDto[] | null, list: ServerDto[] | null): string[] {
  const seen = new Set<string>();
  for (const s of [...(favorites ?? []), ...(list ?? [])]) if (s.valid) seen.add(s.address);
  return [...seen];
}

/**
 * DESIGN.md 11.22 "Servers": the launcher's favorites and the instance's `servers.dat` (read
 * only), each server with what it says about itself. Servers are contacted only on open and on
 * Refresh or Query more, at most 40 per round, one round at a time; closing cancels the rest.
 * Join starts the instance through the normal start. No primary button: Join is per row. Width 640.
 */
export function ServersDialog({
  instance,
  returnTo,
  onClosed,
}: {
  instance: InstanceDto;
  returnTo: HTMLElement | null;
  onClosed: () => void;
}) {
  const { t } = useTranslation();
  const ids = { favorites: useId(), instance: useId(), reason: useId() };
  const [open, setOpen] = useState(true);
  const [favorites, setFavorites] = useState<Group>({ status: "loading", data: null });
  const [list, setList] = useState<Group>({ status: "loading", data: null });
  const [answers, setAnswers] = useState<Record<string, Answer>>({});
  const [asked, setAsked] = useState<ReadonlySet<string>>(new Set());
  const [pinging, setPinging] = useState(false);
  const [announce, setAnnounce] = useState("");
  const [notice, setNotice] = useState<ErrorDto | null>(null);
  const [removing, setRemoving] = useState<{ server: ServerDto; from: HTMLElement } | null>(null);
  const [joining, setJoining] = useState<string | null>(null);
  const round = useRef<Round | null>(null);
  const joinLock = useRef(false);
  const favoriteLock = useRef(false);
  const refreshRef = useRef<HTMLButtonElement>(null);
  const mounted = useRef(true);

  const startGame = useApp((s) => s.startGame);
  const setView = useApp((s) => s.setView);
  const quitting = useApp((s) => s.quitAsked !== null);
  const gameBusy = useApp((s) => s.launch !== null || s.activeInstance !== null);
  const joinReason = quitting
    ? t("content.locked.quitting")
    : gameBusy
      ? t("servers.joinBusy")
      : null;

  const cancelRound = useCallback(() => {
    const r = round.current;
    if (!r || r.cancelled) return;
    r.cancelled = true;
    if (r.op !== null) api.serversPingCancel(r.op).catch(() => {});
  }, []);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      cancelRound();
    };
  }, [cancelRound]);

  const onPing = (r: Round) => (e: PingEvent) => {
    if (!mounted.current || round.current !== r) return;
    switch (e.event) {
      case "answered":
        r.answered += 1;
        setAnswers((a) => ({ ...a, [e.data.address]: { kind: "ok", status: e.data.status } }));
        return;
      case "failed":
        setAnswers((a) => ({ ...a, [e.data.address]: { kind: "failed", error: e.data.error } }));
        return;
      case "done":
        round.current = null;
        setPinging(false);
        // Addresses a cancelled round left out are not "querying" any more.
        setAnswers((a) => {
          const next = { ...a };
          for (const address of r.addresses)
            if (next[address]?.kind === "pending") delete next[address];
          return next;
        });
        setAnnounce(t("servers.pinged", { answered: r.answered, count: r.addresses.length }));
        return;
    }
  };

  /** One round over `addresses` (at most 40); nothing while a round runs. */
  const ping = async (addresses: string[]) => {
    if (round.current || addresses.length === 0) return;
    const r: Round = { op: null, addresses, answered: 0, cancelled: false };
    round.current = r;
    setPinging(true);
    setNotice(null);
    setAnnounce(t("servers.pinging"));
    setAsked((s) => new Set([...s, ...addresses]));
    setAnswers((a) => {
      const next = { ...a };
      for (const address of addresses) next[address] = { kind: "pending" };
      return next;
    });
    try {
      r.op = await api.serversPing(instance.id, addresses, onPing(r));
      // Closed while the round was being started.
      if (r.cancelled) api.serversPingCancel(r.op).catch(() => {});
    } catch (e) {
      if (round.current !== r) return;
      round.current = null;
      if (!mounted.current) return;
      setPinging(false);
      setAnnounce("");
      setAnswers((a) => {
        const next = { ...a };
        for (const address of addresses) delete next[address];
        return next;
      });
      setAsked((s) => new Set([...s].filter((x) => !addresses.includes(x))));
      setNotice(errorOf(e));
    }
  };

  const loadFavorites = useCallback(async (): Promise<ServerDto[] | null> => {
    setFavorites((g) => ({ status: "loading", data: g.data }));
    try {
      const data = await api.serversFavorites();
      if (mounted.current) setFavorites({ status: "ready", data });
      return data;
    } catch (e) {
      if (mounted.current)
        setFavorites((g) => ({ status: "error", data: g.data, error: errorOf(e) }));
      return null;
    }
  }, []);

  const loadList = useCallback(async (): Promise<ServerDto[] | null> => {
    setList((g) => ({ status: "loading", data: g.data }));
    try {
      const data = await api.serversList(instance.id);
      if (mounted.current) setList({ status: "ready", data });
      return data;
    } catch (e) {
      if (mounted.current) setList((g) => ({ status: "error", data: g.data, error: errorOf(e) }));
      return null;
    }
  }, [instance.id]);

  /** Reads both lists and pings the first 40 of them (on open and on Refresh). */
  const refresh = async () => {
    if (round.current) return;
    setAnswers({});
    setAsked(new Set());
    const [f, l] = await Promise.all([loadFavorites(), loadList()]);
    if (mounted.current) await ping(queue(f, l).slice(0, ROUND));
  };

  // Once on open: the user opened this instance's servers.
  const opened = useRef(false);
  useEffect(() => {
    if (opened.current) return;
    opened.current = true;
    void refresh();
  });

  const rest = queue(favorites.data, list.data).filter((a) => !asked.has(a));

  const join = async (server: ServerDto) => {
    // Before the first await: a double click starts once.
    if (joinReason || joinLock.current || !server.valid) return;
    joinLock.current = true;
    setJoining(server.address);
    setNotice(null);
    try {
      const refused = await startGame(instance.id, server.address);
      if (!mounted.current) return;
      if (refused) {
        setNotice(refused);
      } else {
        setOpen(false);
        setView("play");
      }
    } finally {
      joinLock.current = false;
      if (mounted.current) setJoining(null);
    }
  };

  const favorite = async (server: ServerDto) => {
    if (favoriteLock.current) return;
    favoriteLock.current = true;
    setNotice(null);
    try {
      const added = await api.serverFavoriteAdd(server.name, server.address);
      toast(t("servers.added", { name: isolate(plainText(added.name, LIMITS.name)) }));
      await loadFavorites();
    } catch (e) {
      if (mounted.current) setNotice(errorOf(e));
    } finally {
      favoriteLock.current = false;
    }
  };

  const favoriteAddresses = new Set((favorites.data ?? []).map((f) => f.address));
  const none =
    favorites.status === "ready" &&
    list.status === "ready" &&
    favorites.data.length === 0 &&
    list.data.length === 0;

  const joinButton = (server: ServerDto) => {
    const name = plainText(server.name, LIMITS.name);
    const busy = joining === server.address;
    return (
      <Button
        aria-label={t("servers.joinNamed", { name })}
        aria-disabled={joinReason || joining ? true : undefined}
        aria-describedby={joinReason ? ids.reason : undefined}
        onClick={() => void join(server)}
      >
        {busy && <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />}
        {t("servers.join")}
      </Button>
    );
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) {
          cancelRound();
          setOpen(false);
        }
      }}
      onOpenChangeComplete={(isOpen) => !isOpen && onClosed()}
    >
      <DialogContent
        className="w-160"
        closeLabel={t("common.close")}
        finalFocus={() => returnTo ?? true}
      >
        <DialogTitle>{t("servers.title", { name: isolate(instance.name) })}</DialogTitle>
        <DialogBody className="flex flex-col gap-6">
          {/* Mounted empty, so the first text in it is announced. */}
          <p aria-live="polite" className="sr-only">
            {announce}
          </p>
          {joinReason && (
            <p id={ids.reason} className="flex items-start gap-2 text-small text-muted-foreground">
              <InfoIcon className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
              {joinReason}
            </p>
          )}
          {notice && <ErrorPanel error={notice} autoFocus />}
          {none && (
            <div className="flex flex-col gap-1">
              <h3 className="text-body font-semibold">{t("servers.empty.title")}</h3>
              <p className="text-small text-muted-foreground">{t("servers.empty.body")}</p>
            </div>
          )}

          <section className="flex flex-col gap-3">
            <h3 id={ids.favorites} className="text-body font-semibold">
              {t("servers.favorites")}
            </h3>
            <GroupView
              group={favorites}
              labelledBy={ids.favorites}
              empty={none ? null : t("servers.favoritesEmpty")}
              onRetry={() => void loadFavorites()}
              row={(s) => (
                <ServerRow key={s.address} server={s} answer={answers[s.address]}>
                  {s.valid && joinButton(s)}
                  <Button
                    variant="ghost"
                    aria-label={t("servers.removeNamed", {
                      name: plainText(s.name, LIMITS.name),
                    })}
                    onClick={(e) => setRemoving({ server: s, from: e.currentTarget })}
                  >
                    {t("servers.remove")}
                  </Button>
                </ServerRow>
              )}
            />
            <FavoriteForm
              onAdded={(added) => {
                const name = isolate(plainText(added.name, LIMITS.name));
                toast(
                  favoriteAddresses.has(added.address)
                    ? t("servers.already", { name })
                    : t("servers.added", { name }),
                );
                return loadFavorites();
              }}
            />
          </section>

          {!none && (
            <section className="flex flex-col gap-3">
              <h3 id={ids.instance} className="text-body font-semibold">
                {t("servers.instance")}
              </h3>
              <GroupView
                group={list}
                labelledBy={ids.instance}
                empty={t("servers.instanceEmpty")}
                onRetry={() => void loadList()}
                row={(s) => (
                  <ServerRow key={s.address} server={s} answer={answers[s.address]}>
                    {s.valid && joinButton(s)}
                    {s.valid &&
                      (favoriteAddresses.has(s.address) ? (
                        <span className="flex h-10 items-center text-small text-muted-foreground">
                          {t("servers.isFavorite")}
                        </span>
                      ) : (
                        <Button
                          variant="ghost"
                          aria-label={t("servers.addFavoriteNamed", {
                            name: plainText(s.name, LIMITS.name),
                          })}
                          onClick={() => void favorite(s)}
                        >
                          {t("servers.addFavorite")}
                        </Button>
                      ))}
                  </ServerRow>
                )}
              />
            </section>
          )}

          {rest.length > 0 && (
            <div>
              <Button
                aria-disabled={pinging || undefined}
                onClick={() => void ping(rest.slice(0, ROUND))}
              >
                {t("servers.more")}
              </Button>
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          <Button
            ref={refreshRef}
            aria-disabled={pinging || undefined}
            onClick={() => void refresh()}
          >
            {pinging ? (
              <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />
            ) : (
              <RefreshCwIcon className="size-4" aria-hidden="true" />
            )}
            {t("servers.refresh")}
          </Button>
          <Button onClick={() => setOpen(false)}>{t("common.close")}</Button>
        </DialogFooter>
        {removing && (
          <RemoveFavorite
            key={removing.server.address}
            server={removing.server}
            from={removing.from}
            fallbackFocus={refreshRef}
            onRemoved={async () => {
              toast(
                t("servers.removed", {
                  name: isolate(plainText(removing.server.name, LIMITS.name)),
                }),
              );
              await loadFavorites();
            }}
            onClosed={() => setRemoving(null)}
          />
        )}
      </DialogContent>
    </Dialog>
  );
}

/** A group's list, its skeleton while it first loads, its empty sentence or its error. */
function GroupView({
  group,
  labelledBy,
  empty,
  onRetry,
  row,
}: {
  group: Group;
  labelledBy: string;
  /** Shown for an empty list; `null` when the dialog says it once for both groups. */
  empty: string | null;
  onRetry: () => void;
  row: (server: ServerDto) => ReactNode;
}) {
  const data = group.data;
  return (
    <>
      {group.status === "error" && <ErrorPanel error={group.error} onRetry={onRetry} />}
      {data === null ? (
        group.status === "loading" && (
          <Delayed>
            <ul className="flex flex-col" aria-hidden="true">
              {[0, 1].map((i) => (
                <li key={i} data-slot="skeleton-row" className="flex h-16 items-center gap-4">
                  <Skeleton className="size-8" />
                  <Skeleton className="h-4 w-48" />
                </li>
              ))}
            </ul>
          </Delayed>
        )
      ) : data.length === 0 ? (
        empty && <p className="text-small text-muted-foreground">{empty}</p>
      ) : (
        <ul aria-labelledby={labelledBy} className="flex flex-col">
          {data.map(row)}
        </ul>
      )}
    </>
  );
}

/** One server: its favicon or the neutral mark, name, address, what it said, its actions. */
function ServerRow({
  server,
  answer,
  children,
}: {
  server: ServerDto;
  answer: Answer | undefined;
  children: ReactNode;
}) {
  const { t, i18n } = useTranslation();
  const ok = answer?.kind === "ok" ? answer.status : null;
  const favicon = ok?.favicon && FAVICON.test(ok.favicon) ? ok.favicon : null;
  // Every text from a server or a list is a plain text node, cleaned and isolated.
  return (
    <li className="flex min-h-16 items-start gap-4 border-t border-border py-3 first:border-t-0">
      {favicon ? (
        <img src={favicon} alt="" width={32} height={32} className="size-8 rounded-sm" />
      ) : (
        <span
          aria-hidden="true"
          className="flex size-8 items-center justify-center rounded-sm bg-hover text-muted-foreground"
        >
          <ServerIcon className="size-[18px]" />
        </span>
      )}
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <bdi className="text-body [overflow-wrap:anywhere]">
          {plainText(server.name, LIMITS.name)}
        </bdi>
        <bdi className="font-mono text-small text-muted-foreground [overflow-wrap:anywhere]">
          {plainText(server.address, LIMITS.address)}
        </bdi>
        {!server.valid ? (
          <span className="flex items-start gap-2 text-small text-muted-foreground">
            <CircleAlertIcon className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
            {t("servers.invalid")}
          </span>
        ) : answer?.kind === "pending" ? (
          <span className="flex items-center gap-2 text-small text-muted-foreground">
            <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />
            {t("servers.querying")}
          </span>
        ) : answer?.kind === "failed" ? (
          <span className="flex items-start gap-2 text-small text-muted-foreground">
            <CircleAlertIcon className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
            {t(failedKey(answer.error))}
          </span>
        ) : ok ? (
          <Status status={ok} lang={i18n.language} />
        ) : null}
      </div>
      <div className="flex shrink-0 flex-wrap justify-end gap-2">{children}</div>
    </li>
  );
}

function failedKey(error: ErrorDto): string {
  switch (error.code) {
    case "serverUnreachable":
      return "servers.status.unreachable";
    case "serverTimeout":
      return "servers.status.timeout";
    case "serverAnswerInvalid":
      return "servers.status.unreadable";
    default:
      return "servers.status.failed";
  }
}

function Status({ status, lang }: { status: ServerStatusDto; lang: string }) {
  const { t } = useTranslation();
  const version = status.version ? plainText(status.version, LIMITS.version) : "";
  const motd = status.motd
    .slice(0, 2)
    .map((line) => plainText(line, LIMITS.motd))
    .filter((line) => line !== "");
  const players = playerCaption(status.players, status.online, lang, t);
  return (
    <>
      <span className="flex flex-wrap gap-x-3 text-small text-muted-foreground tabular-nums">
        <span>{t("servers.latency", { ms: status.latencyMs })}</span>
        {status.online !== null && status.max !== null && (
          <span>{t("servers.players.count", { online: status.online, max: status.max })}</span>
        )}
        {version && <bdi>{version}</bdi>}
      </span>
      {motd.map((line, i) => (
        <bdi key={i} className="text-small [overflow-wrap:anywhere]">
          {line}
        </bdi>
      ))}
      {players && (
        <bdi className="text-caption text-muted-foreground [overflow-wrap:anywhere]">{players}</bdi>
      )}
    </>
  );
}
