import { Radio } from "@base-ui/react/radio";
import { CheckIcon, LoaderCircleIcon } from "lucide-react";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";
import { Badge } from "@/components/Badge";
import { Delayed } from "@/components/Delayed";
import { Segments } from "@/components/Segments";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogTitle,
} from "@/components/ui/dialog";
import { RadioGroup } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { chipRef } from "@/features/accounts/dialogReturn";
import { InfoBlock } from "@/features/accounts/InfoBlock";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import type { AccountDto } from "@/ipc/bindings/AccountDto";
import type { CapeDto } from "@/ipc/bindings/CapeDto";
import type { ErrorAction } from "@/ipc/bindings/ErrorAction";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { SkinPickDto } from "@/ipc/bindings/SkinPickDto";
import type { SkinProfileDto } from "@/ipc/bindings/SkinProfileDto";
import type { SkinVariantDto } from "@/ipc/bindings/SkinVariantDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { isolate } from "@/lib/bidi";
import { useApp } from "@/stores/app";
import { CapeSides, CapeThumb, SkinSides } from "./FlatView";
import { ResetSkin } from "./ResetSkin";

/** The value of "No cape" in the cape group; a cape id never has a colon. */
const NO_CAPE = "none:";

type Profile =
  | { status: "loading" }
  | { status: "ready"; data: SkinProfileDto }
  | { status: "error"; error: ErrorDto };

/**
 * DESIGN.md 11.23 "Skin and cape": the account's skin flat from both sides, a new skin from a file
 * that Rust opens and checks, the reset to a default skin, and the capes. Not verified against the
 * real service, and it says so. Width 560.
 */
export function SkinsDialog({ account, onClosed }: { account: AccountDto; onClosed: () => void }) {
  const { t } = useTranslation();
  const ids = { skin: useId(), model: useId(), modelHelp: useId(), cape: useId(), reason: useId() };
  const [open, setOpen] = useState(true);
  const [profile, setProfile] = useState<Profile>({ status: "loading" });
  const [variant, setVariant] = useState<SkinVariantDto>("classic");
  const [pick, setPick] = useState<SkinPickDto | null>(null);
  const [busy, setBusy] = useState<"choose" | "upload" | null>(null);
  const [skinError, setSkinError] = useState<ErrorDto | null>(null);
  const [capeSending, setCapeSending] = useState<string | null>(null);
  const [capeError, setCapeError] = useState<ErrorDto | null>(null);
  const [resetFrom, setResetFrom] = useState<HTMLElement | null>(null);
  const [announce, setAnnounce] = useState("");
  const skinLock = useRef(false);
  const capeLock = useRef(false);
  const chooseRef = useRef<HTMLButtonElement>(null);
  const mounted = useRef(true);
  const openSignIn = useApp((s) => s.openSignIn);

  const load = useCallback(async () => {
    setProfile({ status: "loading" });
    try {
      const data = await api.skinsProfile(account.id);
      if (!mounted.current) return;
      setProfile({ status: "ready", data });
      setVariant(data.skin?.variant ?? "classic");
    } catch (e) {
      if (mounted.current) setProfile({ status: "error", error: errorOf(e) });
    }
  }, [account.id]);

  useEffect(() => {
    mounted.current = true;
    void load();
    return () => {
      mounted.current = false;
    };
  }, [load]);

  const show = (data: SkinProfileDto) => setProfile({ status: "ready", data });
  // An expired sign-in: this dialog makes way for signing in this account again.
  const onAction = (a: ErrorAction) => {
    if (a.kind === "signIn") openSignIn({ id: account.id, name: account.name });
  };

  const choose = async () => {
    if (skinLock.current) return;
    skinLock.current = true;
    setBusy("choose");
    setSkinError(null);
    try {
      const choice = await api.skinChoose();
      if (mounted.current && choice.kind === "picked") {
        setPick(choice.pick);
        setAnnounce(t("skins.picked"));
      }
    } catch (e) {
      if (mounted.current) setSkinError(errorOf(e));
    } finally {
      skinLock.current = false;
      if (mounted.current) setBusy(null);
    }
  };

  const upload = async () => {
    if (!pick || skinLock.current) return;
    skinLock.current = true;
    setBusy("upload");
    setSkinError(null);
    setAnnounce(t("skins.uploading"));
    try {
      const data = await api.skinUpload(account.id, pick.previewId, variant);
      if (!mounted.current) return;
      show(data);
      setPick(null);
      setAnnounce("");
      toast(t("skins.uploaded"));
    } catch (e) {
      if (mounted.current) {
        setAnnounce("");
        setSkinError(errorOf(e));
      }
    } finally {
      skinLock.current = false;
      if (mounted.current) setBusy(null);
    }
  };

  const sendCape = async (value: string) => {
    if (capeLock.current) return;
    capeLock.current = true;
    setCapeSending(value);
    setCapeError(null);
    try {
      const data =
        value === NO_CAPE ? await api.capeHide(account.id) : await api.capeShow(account.id, value);
      if (!mounted.current) return;
      show(data);
      toast(t(value === NO_CAPE ? "skins.capeHidden" : "skins.capeChanged"));
    } catch (e) {
      if (mounted.current) setCapeError(errorOf(e));
    } finally {
      capeLock.current = false;
      if (mounted.current) setCapeSending(null);
    }
  };

  const ready = profile.status === "ready" ? profile.data : null;
  const activeCape = ready?.capes.find((c) => c.active) ?? null;
  // A refused file or an expired preview is not tried again; a refused upload of a file is.
  const retryUpload =
    skinError && pick && skinError.code !== "skinInvalid" && skinError.code !== "invalidInput"
      ? upload
      : undefined;
  const uploadReason = !pick ? t("skins.uploadReason") : null;

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => !next && setOpen(false)}
      onOpenChangeComplete={(isOpen) => !isOpen && onClosed()}
    >
      <DialogContent className="w-140" closeLabel={t("common.close")} finalFocus={chipRef}>
        <DialogTitle>{t("skins.title", { name: isolate(account.name) })}</DialogTitle>
        <DialogBody className="flex flex-col gap-6">
          <p aria-live="polite" className="sr-only">
            {announce}
          </p>
          <InfoBlock title={<Badge className="self-start">{t("skins.notVerified")}</Badge>}>
            <p className="text-small">{t("skins.notice")}</p>
          </InfoBlock>
          {profile.status === "loading" && (
            <Delayed>
              <div aria-busy="true" className="flex gap-4">
                <Skeleton className="h-48 w-24" />
                <Skeleton className="h-48 w-24" />
              </div>
            </Delayed>
          )}
          {profile.status === "error" && (
            <ErrorPanel error={profile.error} onRetry={load} onAction={onAction} />
          )}
          {ready && (
            <>
              <section aria-labelledby={ids.skin} className="flex flex-col gap-4">
                <h3 id={ids.skin} className="text-body font-semibold">
                  {t("skins.skin")}
                </h3>
                <div className="flex flex-wrap items-end gap-4">
                  <SkinPreview profile={ready} pick={pick} variant={variant} />
                  {activeCape?.texture && <CapeSides texture={activeCape.texture} />}
                </div>
                {pick && <p className="text-small text-muted-foreground">{t("skins.chosen")}</p>}
                <div className="flex flex-col gap-2">
                  <span id={ids.model} className="text-label">
                    {t("skins.model")}
                  </span>
                  <Segments
                    value={variant}
                    onChange={setVariant}
                    labelledBy={ids.model}
                    describedBy={ids.modelHelp}
                    options={[
                      { value: "classic", label: t("skins.classic") },
                      { value: "slim", label: t("skins.slim") },
                    ]}
                  />
                  <p id={ids.modelHelp} className="text-small text-muted-foreground">
                    {t("skins.modelHelp")}
                  </p>
                </div>
                <div className="flex flex-wrap gap-2">
                  <Button
                    ref={chooseRef}
                    aria-disabled={busy !== null || undefined}
                    onClick={() => void choose()}
                  >
                    {busy === "choose" && (
                      <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />
                    )}
                    {busy === "choose"
                      ? t("skins.choosing")
                      : pick
                        ? t("skins.chooseOther")
                        : t("skins.choose")}
                  </Button>
                  {ready.skin && (
                    <Button
                      variant="ghost"
                      aria-disabled={busy !== null || undefined}
                      onClick={(e) => busy === null && setResetFrom(e.currentTarget)}
                    >
                      {t("skins.reset.open")}
                    </Button>
                  )}
                </div>
                {skinError && (
                  <ErrorPanel
                    error={skinError}
                    autoFocus
                    onRetry={retryUpload}
                    onAction={onAction}
                  />
                )}
              </section>
              <section aria-labelledby={ids.cape} className="flex flex-col gap-4">
                <h3 id={ids.cape} className="text-body font-semibold">
                  {t("skins.cape")}
                </h3>
                {ready.capes.length === 0 ? (
                  <p className="text-small text-muted-foreground">{t("skins.noCapes")}</p>
                ) : (
                  <RadioGroup
                    value={capeSending ?? activeCape?.id ?? NO_CAPE}
                    onValueChange={(v) => void sendCape(v as string)}
                    aria-labelledby={ids.cape}
                    aria-busy={capeSending !== null || undefined}
                    className="flex-col gap-1"
                  >
                    <CapeItem value={NO_CAPE} sending={capeSending === NO_CAPE}>
                      {t("skins.noCape")}
                    </CapeItem>
                    {ready.capes.map((c) => (
                      <CapeItem key={c.id} value={c.id} sending={capeSending === c.id} cape={c}>
                        {c.alias ? isolate(c.alias) : t("skins.unnamedCape")}
                      </CapeItem>
                    ))}
                  </RadioGroup>
                )}
                {capeError && <ErrorPanel error={capeError} autoFocus onAction={onAction} />}
              </section>
            </>
          )}
        </DialogBody>
        <DialogFooter>
          <Button onClick={() => setOpen(false)}>{t("common.close")}</Button>
          <Button
            variant="primary"
            aria-disabled={!pick || busy !== null || undefined}
            aria-describedby={uploadReason ? ids.reason : undefined}
            onClick={() => void upload()}
          >
            {busy === "upload" && (
              <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />
            )}
            {busy === "upload" ? t("skins.uploading") : t("skins.upload")}
          </Button>
          <span id={ids.reason} className="sr-only">
            {uploadReason}
          </span>
        </DialogFooter>
        {resetFrom && ready && (
          <ResetSkin
            account={account}
            from={resetFrom}
            fallbackFocus={chooseRef}
            onDone={(data) => {
              show(data);
              toast(t("skins.reset.done"));
            }}
            onClosed={() => setResetFrom(null)}
          />
        )}
      </DialogContent>
    </Dialog>
  );
}

/** The chosen file, the account's skin, or an empty field that says why there is no picture. */
function SkinPreview({
  profile,
  pick,
  variant,
}: {
  profile: SkinProfileDto;
  pick: SkinPickDto | null;
  variant: SkinVariantDto;
}) {
  const { t } = useTranslation();
  if (pick) return <SkinSides texture={pick.texture} variant={variant} />;
  if (profile.skin?.texture)
    return <SkinSides texture={profile.skin.texture} variant={profile.skin.variant} />;
  const [title, body] = profile.skin
    ? [t("skins.noPreview"), t("skins.noPreviewHint")]
    : [t("skins.default"), t("skins.defaultHint")];
  // The size of the two sides, so the layout does not jump when a file is chosen.
  return (
    <div className="flex h-48 w-52 flex-col justify-center gap-1 rounded-md border border-border bg-background p-4">
      <p className="text-label">{title}</p>
      <p className="text-small text-muted-foreground">{body}</p>
    </div>
  );
}

/** A row of the cape group: check slot, the cape from behind when there is a picture, its name. */
function CapeItem({
  value,
  sending,
  cape,
  children,
}: {
  value: string;
  sending: boolean;
  cape?: CapeDto;
  children: string;
}) {
  return (
    <Radio.Root
      value={value}
      className="flex min-h-10 w-full items-center gap-2 rounded-md border border-input bg-secondary py-1 pr-4 pl-3 text-left text-small text-foreground select-none hover:bg-hover data-checked:border-foreground data-checked:bg-selected"
    >
      <span className="flex size-4 shrink-0 items-center justify-center">
        <Radio.Indicator>
          <CheckIcon className="size-4" aria-hidden="true" />
        </Radio.Indicator>
      </span>
      {cape?.texture && <CapeThumb texture={cape.texture} />}
      <span className="min-w-0 flex-1 [overflow-wrap:anywhere]">{children}</span>
      {sending && <LoaderCircleIcon className="spinner size-4 shrink-0" aria-hidden="true" />}
    </Radio.Root>
  );
}
