package io.github.clemensjl.hengst.mod.common.hud;

import io.github.clemensjl.hengst.mod.common.platform.Canvas;

/**
 * A parametric crosshair as a list of filled rectangles relative to the centre pixel, kept in one reused
 * {@code int[]} ({@link #STRIDE} ints per rectangle: x1, y1, x2 exclusive, y2 exclusive, ARGB). The list is rebuilt
 * only when {@link #configure} gets other values; {@link #draw} then costs one {@link Canvas#fill} per rectangle and
 * allocates nothing. With the outline on, every rectangle first appears one pixel wider on each side in opaque black,
 * then all coloured rectangles follow, so the colour always lies on top. Client thread only.
 *
 * <p>Shapes, with {@code t} the thickness and the centre square {@code [lo, lo + t)} on both axes
 * ({@code lo = -(t - 1) / 2}): {@link #CROSS} four arms of {@code length} at {@code gap} from the centre square (two
 * bars through the centre when the gap is 0); {@link #DOT} the centre square; {@link #CROSS_DOT} both; {@link #CIRCLE}
 * a ring of thickness {@code t} whose outer radius is {@code gap + length}, the reach of the cross's arms, so switching
 * the shape keeps the size. Ring pixels are those whose centre lies within the outer and outside the inner radius (both
 * plus half a pixel); rows with the same spans are merged into one rectangle.
 */
public final class CrosshairModel {
    public static final int CROSS = 0;
    public static final int DOT = 1;
    public static final int CROSS_DOT = 2;
    public static final int CIRCLE = 3;
    /** Ints per rectangle in {@link #buffer()}. */
    public static final int STRIDE = 5;
    public static final int OUTLINE_ARGB = 0xFF000000;

    private int[] rects = new int[0];
    private int count;
    private int rebuilds;
    private boolean configured;
    private int shape;
    private int length;
    private int thickness;
    private int gap;
    private boolean outline;
    private int argb;

    /**
     * Sets the parameters; rebuilds the rectangles only if one of them differs from the last call (then allocates at
     * most a larger buffer). Returns whether it rebuilt. Values are taken as given: the options clamp them.
     */
    public boolean configure(int shape, int length, int thickness, int gap, boolean outline, int argb) {
        if (configured && shape == this.shape && length == this.length && thickness == this.thickness
                && gap == this.gap && outline == this.outline && argb == this.argb) {
            return false;
        }
        configured = true;
        this.shape = shape;
        this.length = length;
        this.thickness = thickness;
        this.gap = gap;
        this.outline = outline;
        this.argb = argb;
        rebuild();
        rebuilds++;
        return true;
    }

    private void rebuild() {
        int radius = gap + length;
        // most coloured rectangles a shape can need: two per ring row, five for the cross with a dot
        int most = shape == CIRCLE ? 2 * (2 * radius + 1) : 5;
        int needed = most * STRIDE * (outline ? 2 : 1);
        if (rects.length < needed) {
            rects = new int[needed];
        }
        count = 0;
        int lo = -(thickness - 1) / 2;
        int hi = lo + thickness;
        if (shape == CIRCLE) {
            ring(radius, radius - thickness);
        } else {
            if (shape == CROSS || shape == CROSS_DOT) {
                if (gap == 0) {
                    add(lo - length, lo, hi + length, hi);
                    add(lo, lo - length, hi, hi + length);
                } else {
                    add(hi + gap, lo, hi + gap + length, hi);
                    add(lo - gap - length, lo, lo - gap, hi);
                    add(lo, lo - gap - length, hi, lo - gap);
                    add(lo, hi + gap, hi, hi + gap + length);
                }
            }
            // with a gap of 0 the bars already cover the centre square
            if (shape == DOT || (shape == CROSS_DOT && gap != 0)) {
                add(lo, lo, hi, hi);
            }
        }
        if (outline) {
            int n = count;
            System.arraycopy(rects, 0, rects, n * STRIDE, n * STRIDE);
            for (int i = 0; i < n; i++) {
                int o = i * STRIDE;
                rects[o] -= 1;
                rects[o + 1] -= 1;
                rects[o + 2] += 1;
                rects[o + 3] += 1;
                rects[o + 4] = OUTLINE_ARGB;
            }
            count = 2 * n;
        }
    }

    /** Ring rows from top to bottom; a row with the same spans as the row above extends that row's rectangles. */
    private void ring(int outer, int inner) {
        int outerSq = (2 * outer + 1) * (2 * outer + 1);
        int innerSq = inner < 0 ? -1 : (2 * inner + 1) * (2 * inner + 1);
        int prevOuter = -1;
        int prevInner = -2;
        int prevStart = -1;
        for (int y = -outer; y <= outer; y++) {
            int yy = 4 * y * y;
            int xo = halfSpan(outerSq - yy);
            if (xo < 0) {
                prevOuter = -1;
                continue;
            }
            // xi: last x inside the inner disc on this row, -1 if the inner disc does not reach the row
            int xi = innerSq < 0 ? -1 : halfSpan(innerSq - yy);
            if (xo == prevOuter && xi == prevInner) {
                for (int i = prevStart; i < count; i++) {
                    rects[i * STRIDE + 3] = y + 1;
                }
                continue;
            }
            prevOuter = xo;
            prevInner = xi;
            prevStart = count;
            if (xi < 0) {
                add(-xo, y, xo + 1, y + 1);
            } else if (xi < xo) {
                add(-xo, y, -xi, y + 1);
                add(xi + 1, y, xo + 1, y + 1);
            }
        }
    }

    /** Largest x with {@code 4 x^2 <= limit}, or -1 if even x = 0 is outside. */
    private static int halfSpan(int limit) {
        if (limit < 0) {
            return -1;
        }
        int x = 0;
        while (4 * (x + 1) * (x + 1) <= limit) {
            x++;
        }
        return x;
    }

    private void add(int x1, int y1, int x2, int y2) {
        int o = count * STRIDE;
        rects[o] = x1;
        rects[o + 1] = y1;
        rects[o + 2] = x2;
        rects[o + 3] = y2;
        rects[o + 4] = argb;
        count++;
    }

    /** Number of rectangles in {@link #buffer()}. */
    public int count() {
        return count;
    }

    /** The rectangles, {@link #STRIDE} ints each; only the first {@link #count()} are valid. Do not modify. */
    public int[] buffer() {
        return rects;
    }

    /** How often the rectangles were rebuilt; for tests. */
    public int rebuilds() {
        return rebuilds;
    }

    /** Fills every rectangle around the centre pixel (cx, cy). No allocation. */
    public void draw(Canvas canvas, int cx, int cy) {
        int[] r = rects;
        int n = count * STRIDE;
        for (int o = 0; o < n; o += STRIDE) {
            canvas.fill(cx + r[o], cy + r[o + 1], cx + r[o + 2], cy + r[o + 3], r[o + 4]);
        }
    }
}
