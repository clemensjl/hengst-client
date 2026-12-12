import type { SkinVariantDto } from "@/ipc/bindings/SkinVariantDto";

/** RGBA pixels, row by row, as `ImageData` holds them. */
export interface Pixels {
  width: number;
  height: number;
  data: Uint8ClampedArray;
}

/** A flat front and back view. */
export interface Views {
  front: Pixels;
  back: Pixels;
}

/** A face of the texture: its corner, its size, where it goes in the view, and whether it is flipped. */
interface Face {
  sx: number;
  sy: number;
  w: number;
  h: number;
  dx: number;
  dy: number;
  mirror?: boolean;
  /** Second layer: blended over what is there; the first layer is drawn opaque. */
  over?: boolean;
}

const blank = (width: number, height: number): Pixels => ({
  width,
  height,
  data: new Uint8ClampedArray(width * height * 4),
});

function draw(src: Pixels, dst: Pixels, f: Face) {
  for (let j = 0; j < f.h; j++) {
    for (let i = 0; i < f.w; i++) {
      const sx = f.sx + (f.mirror ? f.w - 1 - i : i);
      const s = ((f.sy + j) * src.width + sx) * 4;
      const d = ((f.dy + j) * dst.width + f.dx + i) * 4;
      const a = src.data[s + 3];
      if (!f.over) {
        dst.data.set(src.data.subarray(s, s + 3), d);
        dst.data[d + 3] = 255;
      } else if (a > 0) {
        for (let c = 0; c < 3; c++)
          dst.data[d + c] = Math.round(
            dst.data[d + c] + ((src.data[s + c] - dst.data[d + c]) * a) / 255,
          );
        dst.data[d + 3] = 255;
      }
    }
  }
}

/**
 * The flat front and back of a skin (16 x 32 each), both layers, the player's right side on the
 * viewer's left in front. A 64 x 32 skin has no left arm and leg of its own and only the hat as
 * second layer; the right ones are mirrored, as the game does. Any other size gives `null`.
 */
export function skinViews(texture: Pixels, variant: SkinVariantDto): Views | null {
  const { width, height } = texture;
  if (width !== 64 || (height !== 64 && height !== 32)) return null;
  const modern = height === 64;
  const a = variant === "slim" ? 3 : 4;
  const head = (sx: number, over = false): Face => ({ sx, sy: 8, w: 8, h: 8, dx: 4, dy: 0, over });
  const body = (sx: number, sy: number, over = false): Face => ({
    sx,
    sy,
    w: 8,
    h: 12,
    dx: 4,
    dy: 8,
    over,
  });
  const arm = (sx: number, sy: number, right: boolean, extra: Partial<Face> = {}): Face => ({
    sx,
    sy,
    w: a,
    h: 12,
    dx: right ? 4 - a : 12,
    dy: 8,
    ...extra,
  });
  const leg = (sx: number, sy: number, left: boolean, extra: Partial<Face> = {}): Face => ({
    sx,
    sy,
    w: 4,
    h: 12,
    dx: left ? 8 : 4,
    dy: 20,
    ...extra,
  });
  // In the back view the sides swap: an arm or leg goes where the other one is in front.
  const front: Face[] = [head(8), body(20, 20), arm(44, 20, true), leg(4, 20, false)];
  const back: Face[] = [head(24), body(32, 20), arm(48 + a, 20, false), leg(12, 20, true)];
  if (modern) {
    front.push(arm(36, 52, false), leg(20, 52, true));
    back.push(arm(40 + a, 52, true), leg(28, 52, false));
    const over = { over: true };
    front.push(body(20, 36, true), arm(44, 36, true, over), arm(52, 52, false, over));
    front.push(leg(4, 36, false, over), leg(4, 52, true, over));
    back.push(body(32, 36, true), arm(48 + a, 36, false, over), arm(56 + a, 52, true, over));
    back.push(leg(12, 36, true, over), leg(12, 52, false, over));
  } else {
    const mirror = { mirror: true };
    front.push(arm(44, 20, false, mirror), leg(4, 20, true, mirror));
    back.push(arm(48 + a, 20, true, mirror), leg(12, 20, false, mirror));
  }
  front.push(head(40, true));
  back.push(head(56, true));
  const views = { front: blank(16, 32), back: blank(16, 32) };
  for (const f of front) draw(texture, views.front, f);
  for (const f of back) draw(texture, views.back, f);
  return views;
}

/**
 * The flat sides of a cape (10 x 16 each): the outer side, seen from behind, and the inner side,
 * which faces the player's back. Only the 64 x 32 layout is known; any other size gives `null`.
 */
export function capeViews(texture: Pixels): Views | null {
  if (texture.width !== 64 || texture.height !== 32) return null;
  const views = { front: blank(10, 16), back: blank(10, 16) };
  draw(texture, views.back, { sx: 1, sy: 1, w: 10, h: 16, dx: 0, dy: 0 });
  draw(texture, views.front, { sx: 12, sy: 1, w: 10, h: 16, dx: 0, dy: 0 });
  return views;
}
