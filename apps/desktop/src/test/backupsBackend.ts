// Test helper: a fake backend for the instance list and the backup commands, on top of `mockIPC`.
// It records every call, keeps a list of backups that create and delete change, plays the
// channel of `backup_create` and lets a test decide what each command answers.
import { mockIPC } from "@tauri-apps/api/mocks";
import type { BackupDto } from "@/ipc/bindings/BackupDto";
import type { BackupEvent } from "@/ipc/bindings/BackupEvent";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { InstanceDto } from "@/ipc/bindings/InstanceDto";
import type { RestoredDto } from "@/ipc/bindings/RestoredDto";
import type { Call } from "./instancesBackend";

export { deferred, err, instance } from "./instancesBackend";

/** A backup made at `createdAt` (unix seconds). */
export const backup = (createdAt: number, extra: Partial<BackupDto> = {}): BackupDto => ({
  name: `backup-${createdAt}.zip`,
  createdAt,
  files: 2,
  bytes: 4096,
  size: 3 * 1024 * 1024,
  otherInstance: false,
  ...extra,
});

export function backupsBackend(instances: InstanceDto[], backups: BackupDto[] = []) {
  const calls: Call[] = [];
  const channels: { onmessage?: (e: BackupEvent) => void }[] = [];
  const b = {
    calls,
    instances,
    backups,
    listFails: null as ErrorDto | null,
    /** Held until resolved: `backups_list` answers only then. */
    listGate: null as Promise<void> | null,
    createFails: null as ErrorDto | null,
    /** What `backup_restore` answers; a thrown `ErrorDto` is a refusal. */
    restore: (_name: string, _other: boolean): RestoredDto => ({ previousKept: false, reset: [] }),
    /** Held until resolved: `backup_restore` answers only then. */
    restoreGate: null as Promise<void> | null,
    deleteFails: null as ErrorDto | null,
    openFails: null as ErrorDto | null,
    count: (cmd: string) => calls.filter((c) => c.cmd === cmd).length,
    of: (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args),
    /** The channel of the last `backup_create`. */
    channel: () => channels[channels.length - 1],
    emit: (e: BackupEvent) => channels[channels.length - 1].onmessage?.(e),
  };
  mockIPC(async (cmd, payload) => {
    const args = (payload ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args });
    switch (cmd) {
      case "instances_list":
        return { instances: b.instances, incomplete: false };
      case "backups_list":
        if (b.listGate) await b.listGate;
        if (b.listFails) throw b.listFails;
        return b.backups;
      case "backup_create":
        if (b.createFails) throw b.createFails;
        channels.push(args.channel as { onmessage?: (e: BackupEvent) => void });
        return channels.length;
      case "backup_cancel":
        return true;
      case "backup_restore":
        if (b.restoreGate) await b.restoreGate;
        return b.restore(args.name as string, args.otherInstance as boolean);
      case "backup_delete":
        if (b.deleteFails) throw b.deleteFails;
        b.backups = b.backups.filter((x) => x.name !== args.name);
        return;
      case "open_location":
        if (b.openFails) throw b.openFails;
        return;
      default:
        return;
    }
  });
  return b;
}
