import { useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { SkinVariantDto } from "@/ipc/bindings/SkinVariantDto";
import { capeViews, type Pixels, skinViews } from "./texture";

/** Screen pixels per texture pixel in the large views: a skin side is 96 x 192, a cape side 60 x 96. */
const SCALE = 6;
/** What the dialog shows: a PNG as a data URL from Rust, nothing else (the backend checked it). */
const PNG = /^data:image\/png;base64,[A-Za-z0-9+/]+={0,2}$/;

/** The pixels of a texture once the web view decoded it; `null` before and when it cannot. */
function useTexture(src: string): Pixels | null {
  const [decoded, setDecoded] = useState<{ src: string; pixels: Pixels } | null>(null);
  useEffect(() => {
    if (!PNG.test(src)) return;
    let live = true;
    const img = new Image();
    img.onload = () => {
      if (!live) return;
      const canvas = document.createElement("canvas");
      canvas.width = img.naturalWidth;
      canvas.height = img.naturalHeight;
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.drawImage(img, 0, 0);
      setDecoded({ src, pixels: ctx.getImageData(0, 0, canvas.width, canvas.height) });
    };
    img.src = src;
    return () => {
      live = false;
    };
  }, [src]);
  return decoded?.src === src ? decoded.pixels : null;
}

/**
 * One flat side, drawn pixel for pixel at a fixed size; empty until the texture is decoded.
 * Without `label` it is decoration and hidden from assistive technology.
 */
function Side({
  view,
  width,
  height,
  label,
  scale = SCALE,
}: {
  view: Pixels | null;
  width: number;
  height: number;
  label?: string;
  scale?: number;
}) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const ctx = view && ref.current?.getContext("2d");
    if (!ctx || !view) return;
    const data = ctx.createImageData(view.width, view.height);
    data.data.set(view.data);
    ctx.putImageData(data, 0, 0);
  }, [view]);
  return (
    <canvas
      ref={ref}
      width={width}
      height={height}
      {...(label ? { role: "img", "aria-label": label } : { "aria-hidden": true })}
      className="shrink-0 [image-rendering:pixelated]"
      style={{ width: width * scale, height: height * scale }}
    />
  );
}

/** DESIGN.md 11.23: the skin from the front and from behind, side by side, flat. */
export function SkinSides({ texture, variant }: { texture: string; variant: SkinVariantDto }) {
  const { t } = useTranslation();
  const pixels = useTexture(texture);
  const views = useMemo(() => (pixels ? skinViews(pixels, variant) : null), [pixels, variant]);
  return (
    <>
      <Side view={views?.front ?? null} width={16} height={32} label={t("skins.front")} />
      <Side view={views?.back ?? null} width={16} height={32} label={t("skins.back")} />
    </>
  );
}

/** The cape from the front (its inner side) and from behind, flat. */
export function CapeSides({ texture }: { texture: string }) {
  const { t } = useTranslation();
  const pixels = useTexture(texture);
  const views = useMemo(() => (pixels ? capeViews(pixels) : null), [pixels]);
  return (
    <>
      <Side view={views?.front ?? null} width={10} height={16} label={t("skins.capeFront")} />
      <Side view={views?.back ?? null} width={10} height={16} label={t("skins.capeBack")} />
    </>
  );
}

/** A small view of a cape from behind, for its row in the list; the row's name says which it is. */
export function CapeThumb({ texture }: { texture: string }) {
  const pixels = useTexture(texture);
  const views = useMemo(() => (pixels ? capeViews(pixels) : null), [pixels]);
  return <Side view={views?.back ?? null} width={10} height={16} scale={2} />;
}
