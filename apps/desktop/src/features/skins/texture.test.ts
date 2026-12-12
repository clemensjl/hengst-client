import { describe, expect, it } from "vitest";
import { capeViews, type Pixels, skinViews } from "./texture";

type Rgba = [number, number, number, number];

const picture = (width: number, height: number): Pixels => ({
  width,
  height,
  data: new Uint8ClampedArray(width * height * 4),
});

function fill(p: Pixels, x: number, y: number, w: number, h: number, color: Rgba) {
  for (let j = y; j < y + h; j++)
    for (let i = x; i < x + w; i++) p.data.set(color, (j * p.width + i) * 4);
}

const at = (p: Pixels, x: number, y: number): Rgba => {
  const o = (y * p.width + x) * 4;
  return [p.data[o], p.data[o + 1], p.data[o + 2], p.data[o + 3]];
};

/** Every pixel of a rectangle of the view has `color`. */
function expectArea(p: Pixels, x: number, y: number, w: number, h: number, color: Rgba) {
  for (let j = y; j < y + h; j++)
    for (let i = x; i < x + w; i++) expect(at(p, i, j), `pixel ${i},${j}`).toEqual(color);
}

const CLEAR: Rgba = [0, 0, 0, 0];
const HEAD_FRONT: Rgba = [10, 0, 0, 255];
const HEAD_BACK: Rgba = [11, 0, 0, 255];
const BODY_FRONT: Rgba = [20, 0, 0, 255];
const BODY_BACK: Rgba = [21, 0, 0, 255];
const RARM_FRONT: Rgba = [30, 0, 0, 255];
const RARM_BACK: Rgba = [31, 0, 0, 255];
const LARM_FRONT: Rgba = [40, 0, 0, 255];
const LARM_BACK: Rgba = [41, 0, 0, 255];
const RLEG_FRONT: Rgba = [50, 0, 0, 255];
const RLEG_BACK: Rgba = [51, 0, 0, 255];
const LLEG_FRONT: Rgba = [60, 0, 0, 255];
const LLEG_BACK: Rgba = [61, 0, 0, 255];

/** A 64 x 64 skin with one color per face that a flat view shows; arms 4 or 3 px wide. */
function modern(slim = false): Pixels {
  const p = picture(64, 64);
  const a = slim ? 3 : 4;
  fill(p, 8, 8, 8, 8, HEAD_FRONT);
  fill(p, 24, 8, 8, 8, HEAD_BACK);
  fill(p, 20, 20, 8, 12, BODY_FRONT);
  fill(p, 32, 20, 8, 12, BODY_BACK);
  fill(p, 44, 20, a, 12, RARM_FRONT);
  fill(p, 48 + a, 20, a, 12, RARM_BACK);
  fill(p, 36, 52, a, 12, LARM_FRONT);
  fill(p, 40 + a, 52, a, 12, LARM_BACK);
  fill(p, 4, 20, 4, 12, RLEG_FRONT);
  fill(p, 12, 20, 4, 12, RLEG_BACK);
  fill(p, 20, 52, 4, 12, LLEG_FRONT);
  fill(p, 28, 52, 4, 12, LLEG_BACK);
  return p;
}

describe("skinViews", () => {
  it("lays out the front of a 64 x 64 skin: the player's right side on the viewer's left", () => {
    const { front } = skinViews(modern(), "classic")!;
    expect([front.width, front.height]).toEqual([16, 32]);
    expectArea(front, 4, 0, 8, 8, HEAD_FRONT);
    expectArea(front, 4, 8, 8, 12, BODY_FRONT);
    expectArea(front, 0, 8, 4, 12, RARM_FRONT);
    expectArea(front, 12, 8, 4, 12, LARM_FRONT);
    expectArea(front, 4, 20, 4, 12, RLEG_FRONT);
    expectArea(front, 8, 20, 4, 12, LLEG_FRONT);
    // Beside the head and the legs nothing is drawn.
    expectArea(front, 0, 0, 4, 8, CLEAR);
    expectArea(front, 12, 0, 4, 8, CLEAR);
    expectArea(front, 0, 20, 4, 12, CLEAR);
  });

  it("lays out the back with the sides swapped", () => {
    const { back } = skinViews(modern(), "classic")!;
    expectArea(back, 4, 0, 8, 8, HEAD_BACK);
    expectArea(back, 4, 8, 8, 12, BODY_BACK);
    expectArea(back, 0, 8, 4, 12, LARM_BACK);
    expectArea(back, 12, 8, 4, 12, RARM_BACK);
    expectArea(back, 4, 20, 4, 12, LLEG_BACK);
    expectArea(back, 8, 20, 4, 12, RLEG_BACK);
  });

  it("takes the arms of the slim model 3 px wide and keeps them beside the body", () => {
    const { front, back } = skinViews(modern(true), "slim")!;
    expectArea(front, 1, 8, 3, 12, RARM_FRONT);
    expectArea(front, 0, 8, 1, 12, CLEAR);
    expectArea(front, 12, 8, 3, 12, LARM_FRONT);
    expectArea(front, 15, 8, 1, 12, CLEAR);
    expectArea(back, 1, 8, 3, 12, LARM_BACK);
    expectArea(back, 12, 8, 3, 12, RARM_BACK);
  });

  it("draws the second layer over the first: opaque replaces, half-transparent blends, clear keeps", () => {
    const p = modern();
    // Hat front: one opaque pixel, one at half alpha, the rest clear.
    fill(p, 40, 8, 1, 1, [200, 100, 0, 255]);
    fill(p, 41, 8, 1, 1, [210, 0, 0, 128]);
    // Jacket front, right sleeve front, left pants front.
    fill(p, 20, 36, 1, 1, [1, 2, 3, 255]);
    fill(p, 44, 36, 1, 1, [4, 5, 6, 255]);
    fill(p, 4, 52, 1, 1, [7, 8, 9, 255]);
    // Hat back, left sleeve back.
    fill(p, 56, 8, 1, 1, [9, 9, 9, 255]);
    fill(p, 60, 52, 1, 1, [8, 8, 8, 255]);
    const { front, back } = skinViews(p, "classic")!;
    expect(at(front, 4, 0)).toEqual([200, 100, 0, 255]);
    // 10 + (210 - 10) * 128 / 255, rounded.
    expect(at(front, 5, 0)).toEqual([110, 0, 0, 255]);
    expect(at(front, 6, 0)).toEqual(HEAD_FRONT);
    expect(at(front, 4, 8)).toEqual([1, 2, 3, 255]);
    expect(at(front, 0, 8)).toEqual([4, 5, 6, 255]);
    // The left pants sit over the left leg (viewer's right) in the front view.
    expect(at(front, 8, 20)).toEqual([7, 8, 9, 255]);
    expect(at(front, 4, 20)).toEqual(RLEG_FRONT);
    expect(at(back, 4, 0)).toEqual([9, 9, 9, 255]);
    expect(at(back, 0, 8)).toEqual([8, 8, 8, 255]);
  });

  it("shows the first layer opaque, as the game does", () => {
    const p = modern();
    fill(p, 8, 8, 1, 1, [70, 80, 90, 0]);
    const { front } = skinViews(p, "classic")!;
    expect(at(front, 4, 0)).toEqual([70, 80, 90, 255]);
  });

  it("mirrors the right arm and leg of a 64 x 32 skin for the left ones", () => {
    const p = picture(64, 32);
    fill(p, 8, 8, 8, 8, HEAD_FRONT);
    fill(p, 20, 20, 8, 12, BODY_FRONT);
    // Each column of the right arm and leg fronts has its own color.
    for (let i = 0; i < 4; i++) {
      fill(p, 44 + i, 20, 1, 12, [100 + i, 0, 0, 255]);
      fill(p, 52 + i, 20, 1, 12, [110 + i, 0, 0, 255]);
      fill(p, 4 + i, 20, 1, 12, [120 + i, 0, 0, 255]);
      fill(p, 12 + i, 20, 1, 12, [130 + i, 0, 0, 255]);
    }
    // A hat pixel still counts; a 64 x 32 skin has no other second layer.
    fill(p, 40, 8, 1, 1, [5, 5, 5, 255]);
    const { front, back } = skinViews(p, "classic")!;
    expect([0, 1, 2, 3].map((i) => at(front, i, 8)[0])).toEqual([100, 101, 102, 103]);
    expect([12, 13, 14, 15].map((i) => at(front, i, 8)[0])).toEqual([103, 102, 101, 100]);
    expect([4, 5, 6, 7].map((i) => at(front, i, 20)[0])).toEqual([120, 121, 122, 123]);
    expect([8, 9, 10, 11].map((i) => at(front, i, 20)[0])).toEqual([123, 122, 121, 120]);
    expect([12, 13, 14, 15].map((i) => at(back, i, 8)[0])).toEqual([110, 111, 112, 113]);
    expect([0, 1, 2, 3].map((i) => at(back, i, 8)[0])).toEqual([113, 112, 111, 110]);
    expect([8, 9, 10, 11].map((i) => at(back, i, 20)[0])).toEqual([130, 131, 132, 133]);
    expect([4, 5, 6, 7].map((i) => at(back, i, 20)[0])).toEqual([133, 132, 131, 130]);
    expect(at(front, 4, 0)).toEqual([5, 5, 5, 255]);
    expect(at(front, 4, 8)).toEqual(BODY_FRONT);
  });

  it("refuses a texture of any other size", () => {
    expect(skinViews(picture(64, 16), "classic")).toBeNull();
    expect(skinViews(picture(128, 128), "classic")).toBeNull();
  });
});

describe("capeViews", () => {
  it("shows the outer side from behind and the inner side from the front", () => {
    const p = picture(64, 32);
    fill(p, 1, 1, 10, 16, [1, 1, 1, 255]);
    fill(p, 12, 1, 10, 16, [2, 2, 2, 255]);
    fill(p, 2, 1, 1, 1, [3, 3, 3, 255]);
    const { front, back } = capeViews(p)!;
    expect([back.width, back.height]).toEqual([10, 16]);
    expect(at(back, 0, 0)).toEqual([1, 1, 1, 255]);
    expect(at(back, 1, 0)).toEqual([3, 3, 3, 255]);
    expectArea(back, 2, 0, 8, 16, [1, 1, 1, 255]);
    expectArea(front, 0, 0, 10, 16, [2, 2, 2, 255]);
  });

  it("refuses a texture that is not 64 x 32", () => {
    expect(capeViews(picture(64, 64))).toBeNull();
    expect(capeViews(picture(22, 17))).toBeNull();
  });
});
