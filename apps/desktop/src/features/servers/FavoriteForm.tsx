import { CircleAlertIcon, LoaderCircleIcon } from "lucide-react";
import { useId, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { ErrorPanel } from "@/features/errors/ErrorPanel";
import type { ErrorDto } from "@/ipc/bindings/ErrorDto";
import type { ServerDto } from "@/ipc/bindings/ServerDto";
import { api } from "@/ipc/client";
import { errorOf } from "@/ipc/errors";
import { LIMITS } from "./text";

type Field = "name" | "address";

/**
 * DESIGN.md 11.22: a favorite from a name and an address, labels above the fields. A field says
 * what is wrong once it was left (or on Add), then as it changes; the address check is the
 * backend's (`serverAddressInvalid` at the field). Adding stores the entry; nothing is contacted.
 */
export function FavoriteForm({ onAdded }: { onAdded: (added: ServerDto) => Promise<unknown> }) {
  const { t } = useTranslation();
  const ids = { name: useId(), address: useId(), nameHelp: useId(), addressHelp: useId() };
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  // The address the backend refused, until it changes.
  const [refused, setRefused] = useState<string | null>(null);
  const [shown, setShown] = useState<Record<Field, boolean>>({ name: false, address: false });
  const [adding, setAdding] = useState(false);
  const [error, setError] = useState<ErrorDto | null>(null);
  const working = useRef(false);
  const nameRef = useRef<HTMLInputElement>(null);
  const addressRef = useRef<HTMLInputElement>(null);

  const problems: Record<Field, string | null> = {
    name:
      name.trim() === ""
        ? "servers.form.nameMissing"
        : Array.from(name.trim()).length > LIMITS.name
          ? "servers.form.nameLong"
          : null,
    address:
      address.trim() === ""
        ? "servers.form.addressMissing"
        : refused === address.trim()
          ? "servers.form.addressInvalid"
          : null,
  };
  const problem = (f: Field) => (shown[f] ? problems[f] : null);

  const add = async () => {
    // Before the first await: a double click adds once.
    if (working.current) return;
    if (problems.name || problems.address) {
      setShown({ name: true, address: true });
      (problems.name ? nameRef : addressRef).current?.focus();
      return;
    }
    working.current = true;
    setAdding(true);
    setError(null);
    const typed = address.trim();
    try {
      const added = await api.serverFavoriteAdd(name.trim(), typed);
      await onAdded(added);
      setName("");
      setAddress("");
      setShown({ name: false, address: false });
    } catch (e) {
      const dto = errorOf(e);
      if (dto.code === "serverAddressInvalid") {
        setRefused(typed);
        setShown((s) => ({ ...s, address: true }));
        addressRef.current?.focus();
      } else {
        setError(dto);
      }
    } finally {
      working.current = false;
      setAdding(false);
    }
  };

  const field = (f: Field) => {
    const p = problem(f);
    const help = f === "name" ? ids.nameHelp : ids.addressHelp;
    return (
      <div className="flex min-w-0 flex-1 basis-56 flex-col gap-2">
        <Label htmlFor={ids[f]}>{t(`servers.form.${f}`)}</Label>
        <Input
          ref={f === "name" ? nameRef : addressRef}
          id={ids[f]}
          value={f === "name" ? name : address}
          className={f === "address" ? "font-mono" : undefined}
          aria-invalid={p ? true : undefined}
          aria-describedby={help}
          onChange={(e) => {
            // A pasted line break never becomes part of a name or an address.
            const v = e.target.value.replace(/[\r\n]+/g, "");
            if (f === "name") setName(v);
            else setAddress(v);
          }}
          onBlur={() => setShown((s) => ({ ...s, [f]: true }))}
        />
        {/* The line keeps its height, so an error never moves the button. */}
        <p id={help} className="flex min-h-5 items-start gap-2 text-small">
          {p ? (
            <span className="flex min-w-0 items-start gap-2 text-danger">
              <CircleAlertIcon className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
              {t(p)}
            </span>
          ) : (
            f === "address" && (
              <span className="text-muted-foreground">{t("servers.form.addressHelp")}</span>
            )
          )}
        </p>
      </div>
    );
  };

  return (
    <form
      noValidate
      className="flex flex-col gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        void add();
      }}
    >
      <div className="flex flex-wrap items-start gap-4">
        {field("name")}
        {field("address")}
      </div>
      <div>
        <Button type="submit" aria-disabled={adding || undefined}>
          {adding && <LoaderCircleIcon className="spinner size-4" aria-hidden="true" />}
          {adding ? t("servers.form.adding") : t("servers.form.add")}
        </Button>
      </div>
      {error && <ErrorPanel error={error} autoFocus />}
    </form>
  );
}
