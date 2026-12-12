// Test helper: a fake backend for the account list and the skin commands, on top of `mockIPC`. It
// records every call, keeps the profile that the changes produce, and lets a test decide what each
// command answers.
import { mockIPC } from "@tauri-apps/api/mocks";
import type { AccountDto } from "@/ipc/bindings/AccountDto";
import type { CapeDto } from "@/ipc/bindings/CapeDto";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { SkinChoice } from "@/ipc/bindings/SkinChoice";
import type { SkinProfileDto } from "@/ipc/bindings/SkinProfileDto";
import type { SkinVariantDto } from "@/ipc/bindings/SkinVariantDto";
import type { Call } from "./fakeBackend";

export { account } from "./fakeBackend";

/** A texture as the backend sends it. jsdom never decodes it, so its content does not matter. */
export const PNG = "data:image/png;base64,iVBORw0KGgo=";
export const OTHER_PNG = "data:image/png;base64,iVBORw0KGgoAAAA=";

export const cape = (id: string, alias: string | null, active = false): CapeDto => ({
  id,
  alias,
  active,
  texture: PNG,
});

export const profile = (extra: Partial<SkinProfileDto> = {}): SkinProfileDto => ({
  name: "Mira_K",
  skin: { variant: "classic", texture: PNG },
  capes: [],
  ...extra,
});

export const picked = (previewId = "p1"): SkinChoice => ({
  kind: "picked",
  pick: { previewId, texture: OTHER_PNG, width: 64, height: 64 },
});

export function skinsBackend(accounts: AccountDto[], initial: SkinProfileDto = profile()) {
  const calls: Call[] = [];
  const b = {
    calls,
    accounts,
    profile: initial,
    /** `skins_profile` fails with this. */
    profileFails: null as ErrorDto | null,
    /** Held until resolved: `skins_profile` answers only then. */
    profileGate: null as Promise<void> | null,
    /** What `skin_choose` answers; a thrown `ErrorDto` is a refusal. */
    choice: picked() as SkinChoice,
    chooseFails: null as ErrorDto | null,
    /** The next `skin_upload` calls fail with these, in order. */
    uploadFails: [] as ErrorDto[],
    /** Held until resolved: `skin_upload` answers only then. */
    uploadGate: null as Promise<void> | null,
    resetFails: null as ErrorDto | null,
    capeFails: null as ErrorDto | null,
    count: (cmd: string) => calls.filter((c) => c.cmd === cmd).length,
    of: (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args),
  };
  const withCape = (id: string | null) => ({
    ...b.profile,
    capes: b.profile.capes.map((c) => ({ ...c, active: c.id === id })),
  });
  mockIPC(async (cmd, payload) => {
    const args = (payload ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args });
    switch (cmd) {
      case "accounts_list":
        return { accounts: b.accounts, canSignIn: true };
      case "skins_profile":
        if (b.profileGate) await b.profileGate;
        if (b.profileFails) throw b.profileFails;
        return b.profile;
      case "skin_choose":
        if (b.chooseFails) throw b.chooseFails;
        return b.choice;
      case "skin_upload": {
        if (b.uploadGate) await b.uploadGate;
        const failure = b.uploadFails.shift();
        if (failure) throw failure;
        b.profile = {
          ...b.profile,
          skin: { variant: args.variant as SkinVariantDto, texture: OTHER_PNG },
        };
        return b.profile;
      }
      case "skin_reset":
        if (b.resetFails) throw b.resetFails;
        b.profile = { ...b.profile, skin: null };
        return b.profile;
      case "cape_show":
        if (b.capeFails) throw b.capeFails;
        b.profile = withCape(args.capeId as string);
        return b.profile;
      case "cape_hide":
        if (b.capeFails) throw b.capeFails;
        b.profile = withCape(null);
        return b.profile;
      default:
        return;
    }
  });
  return b;
}
