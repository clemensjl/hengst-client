// Test helper: a fake backend for the instance list and the server commands, on top of `mockIPC`.
// It records every call, keeps the favorites that add and remove change, keeps the channel of
// every ping round and of every join, and lets a test decide what each command answers.
import { mockIPC } from "@tauri-apps/api/mocks";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { PingEvent } from "@/ipc/bindings/PingEvent";
import type { PlayEvent } from "@/ipc/bindings/PlayEvent";
import type { ServerDto } from "@/ipc/bindings/ServerDto";
import type { ServerStatusDto } from "@/ipc/bindings/ServerStatusDto";
import type { Call } from "./instancesBackend";

export { deferred, err, instance } from "./instancesBackend";

/** An entry of a list; its address is usable unless said otherwise. */
export const server = (name: string, address: string, valid = true): ServerDto => ({
  name,
  address,
  valid,
});

/** What a server says about itself. */
export const status = (extra: Partial<ServerStatusDto> = {}): ServerStatusDto => ({
  version: "1.21.11",
  online: 3,
  max: 20,
  players: [],
  motd: ["A server"],
  favicon: null,
  latencyMs: 42,
  ...extra,
});

interface Round {
  op: number;
  addresses: string[];
  channel: { onmessage?: (e: PingEvent) => void };
}

export function serversBackend(
  instances: InstanceDto[],
  favorites: ServerDto[] = [],
  list: ServerDto[] = [],
) {
  const calls: Call[] = [];
  const rounds: Round[] = [];
  const joins: { onmessage?: (e: PlayEvent) => void }[] = [];
  const b = {
    calls,
    rounds,
    instances,
    favorites,
    list,
    listFails: null as ErrorDto | null,
    /** Held until resolved: `servers_list` answers only then. */
    listGate: null as Promise<void> | null,
    /** What `server_favorite_add` answers; a thrown `ErrorDto` is a refusal. */
    add: (name: string, address: string): ServerDto => server(name, address),
    /** Held until resolved: `server_favorite_add` answers only then. */
    addGate: null as Promise<void> | null,
    removeFails: null as ErrorDto | null,
    joinFails: null as ErrorDto | null,
    count: (cmd: string) => calls.filter((c) => c.cmd === cmd).length,
    of: (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args),
    /** Sends `e` on the channel of ping round `i` (default: the last). */
    emit: (e: PingEvent, i = rounds.length - 1) => rounds[i].channel.onmessage?.(e),
    /** Answers every address of round `i` with `answer`, then ends it. */
    finish: (i = rounds.length - 1, answer = status()) => {
      for (const address of rounds[i].addresses)
        rounds[i].channel.onmessage?.({ event: "answered", data: { address, status: answer } });
      rounds[i].channel.onmessage?.({ event: "done" });
    },
    joins,
  };
  mockIPC(async (cmd, payload) => {
    const args = (payload ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args });
    switch (cmd) {
      case "instances_list":
        return { instances: b.instances, incomplete: false };
      case "servers_favorites":
        return b.favorites;
      case "servers_list":
        if (b.listGate) await b.listGate;
        if (b.listFails) throw b.listFails;
        return b.list;
      case "servers_ping": {
        const op = 100 + rounds.length;
        rounds.push({
          op,
          addresses: args.addresses as string[],
          channel: args.channel as Round["channel"],
        });
        return op;
      }
      case "servers_ping_cancel":
        return true;
      case "server_favorite_add": {
        if (b.addGate) await b.addGate;
        const added = b.add(args.name as string, args.address as string);
        if (!b.favorites.some((f) => f.address === added.address))
          b.favorites = [...b.favorites, added];
        return added;
      }
      case "server_favorite_remove":
        if (b.removeFails) throw b.removeFails;
        b.favorites = b.favorites.filter((f) => f.address !== args.address);
        return;
      case "play_join":
        if (b.joinFails) throw b.joinFails;
        joins.push(args.channel as { onmessage?: (e: PlayEvent) => void });
        return 7;
      default:
        return;
    }
  });
  return b;
}
