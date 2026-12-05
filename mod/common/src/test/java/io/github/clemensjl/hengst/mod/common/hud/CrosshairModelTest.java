package io.github.clemensjl.hengst.mod.common.hud;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import org.junit.jupiter.api.Test;

class CrosshairModelTest {
    private static final int WHITE = 0xFFFFFFFF;
    private final CrosshairModel model = new CrosshairModel();

    /** The rectangles relative to the centre pixel, as "x1 y1 x2 y2 argb", in drawing order. */
    private static List<String> rects(CrosshairModel m) {
        List<String> out = new ArrayList<String>();
        int[] b = m.buffer();
        for (int i = 0; i < m.count(); i++) {
            int o = i * CrosshairModel.STRIDE;
            out.add(b[o] + " " + b[o + 1] + " " + b[o + 2] + " " + b[o + 3] + " " + String.format("%08x", b[o + 4]));
        }
        return out;
    }

    @Test void crosshair_rectangles_per_shape() {
        assertTrue(model.configure(CrosshairModel.CROSS, 3, 1, 2, false, WHITE));
        assertEquals(Arrays.asList("3 0 6 1 ffffffff", "-5 0 -2 1 ffffffff", "0 -5 1 -2 ffffffff", "0 3 1 6 ffffffff"),
                rects(model));

        model.configure(CrosshairModel.DOT, 3, 3, 2, false, WHITE);
        assertEquals(Arrays.asList("-1 -1 2 2 ffffffff"), rects(model));

        model.configure(CrosshairModel.CROSS_DOT, 3, 1, 2, false, WHITE);
        assertEquals(Arrays.asList("3 0 6 1 ffffffff", "-5 0 -2 1 ffffffff", "0 -5 1 -2 ffffffff", "0 3 1 6 ffffffff",
                "0 0 1 1 ffffffff"), rects(model));

        // without a gap the arms meet in the middle: two bars, and the dot adds nothing
        model.configure(CrosshairModel.CROSS, 4, 1, 0, false, WHITE);
        assertEquals(Arrays.asList("-4 0 5 1 ffffffff", "0 -4 1 5 ffffffff"), rects(model));
        model.configure(CrosshairModel.CROSS_DOT, 4, 1, 0, false, WHITE);
        assertEquals(Arrays.asList("-4 0 5 1 ffffffff", "0 -4 1 5 ffffffff"), rects(model));

        // thickness 3 is centred on the centre pixel
        model.configure(CrosshairModel.CROSS, 2, 3, 1, false, WHITE);
        assertEquals(Arrays.asList("3 -1 5 2 ffffffff", "-4 -1 -2 2 ffffffff", "-1 -4 2 -2 ffffffff", "-1 3 2 5 ffffffff"),
                rects(model));
    }

    @Test void the_outline_is_drawn_first_one_pixel_wider_in_black() {
        model.configure(CrosshairModel.CROSS, 3, 1, 2, true, 0xFFFF5555);
        assertEquals(Arrays.asList("2 -1 7 2 ff000000", "-6 -1 -1 2 ff000000", "-1 -6 2 -1 ff000000", "-1 2 2 7 ff000000",
                "3 0 6 1 ffff5555", "-5 0 -2 1 ffff5555", "0 -5 1 -2 ffff5555", "0 3 1 6 ffff5555"), rects(model));
    }

    /** Ring between the radii R - thickness and R (R = gap + length), pixel centres measured from the centre pixel. */
    @Test void the_circle_covers_exactly_the_ring_once_with_merged_rows() {
        int[][] cases = {{4, 1, 1}, {4, 2, 1}, {10, 4, 8}, {1, 4, 0}, {3, 1, 0}};
        for (int[] c : cases) {
            int length = c[0], thickness = c[1], gap = c[2];
            model.configure(CrosshairModel.CIRCLE, length, thickness, gap, false, WHITE);
            int r = gap + length;
            int inner = r - thickness;
            Set<Long> covered = new HashSet<Long>();
            int[] b = model.buffer();
            for (int i = 0; i < model.count(); i++) {
                int o = i * CrosshairModel.STRIDE;
                for (int x = b[o]; x < b[o + 2]; x++) {
                    for (int y = b[o + 1]; y < b[o + 3]; y++) {
                        assertTrue(covered.add(((long) x << 32) ^ (y & 0xFFFFFFFFL)), "pixel twice: " + x + "," + y);
                    }
                }
            }
            for (int x = -r - 2; x <= r + 2; x++) {
                for (int y = -r - 2; y <= r + 2; y++) {
                    int d = 4 * x * x + 4 * y * y;
                    boolean in = d <= (2 * r + 1) * (2 * r + 1) && (inner < 0 || d > (2 * inner + 1) * (2 * inner + 1));
                    assertEquals(in, covered.contains(((long) x << 32) ^ (y & 0xFFFFFFFFL)),
                            "R " + r + " t " + thickness + " pixel " + x + "," + y);
                }
            }
            assertTrue(model.count() < 2 * (2 * r + 1), "rows with equal spans are merged: " + model.count());
        }
    }

    @Test void crosshair_buffer_rebuilt_only_on_option_change() {
        assertTrue(model.configure(CrosshairModel.CIRCLE, 6, 2, 3, true, WHITE));
        int[] buffer = model.buffer();
        int rebuilds = model.rebuilds();
        assertFalse(model.configure(CrosshairModel.CIRCLE, 6, 2, 3, true, WHITE));
        assertEquals(rebuilds, model.rebuilds());
        assertSame(buffer, model.buffer());
        assertTrue(model.configure(CrosshairModel.CIRCLE, 6, 2, 3, true, 0xFFFF5555));
        assertEquals(rebuilds + 1, model.rebuilds());
        assertSame(buffer, model.buffer(), "a buffer large enough is reused");
        assertTrue(model.configure(CrosshairModel.CROSS, 6, 2, 3, true, 0xFFFF5555));
        assertEquals(rebuilds + 2, model.rebuilds());
    }

    @Test void draw_fills_each_rectangle_at_the_centre() {
        model.configure(CrosshairModel.DOT, 1, 2, 0, false, WHITE);
        FakeCanvas canvas = new FakeCanvas();
        model.draw(canvas, 159, 119);
        assertEquals(Arrays.asList("fill 159 119 161 121 ffffffff"), canvas.calls);
    }
}
