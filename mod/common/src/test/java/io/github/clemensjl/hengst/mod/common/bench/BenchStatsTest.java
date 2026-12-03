package io.github.clemensjl.hengst.mod.common.bench;

import static org.junit.jupiter.api.Assertions.assertEquals;

import java.util.Arrays;
import org.junit.jupiter.api.Test;

class BenchStatsTest {
    private static final long MS = 1_000_000L;

    private static long[] series(long... millis) {
        long[] out = new long[millis.length];
        for (int i = 0; i < millis.length; i++) {
            out[i] = millis[i] * MS;
        }
        return out;
    }

    /** 99 frames of 10 ms and one of 50 ms, the slow one in the middle: 1040 ms in all. */
    @Test void stats_of_a_known_series() {
        long[] f = new long[100];
        Arrays.fill(f, 10 * MS);
        f[37] = 50 * MS;
        BenchStats s = BenchStats.of(f, 100, 1040 * MS);
        assertEquals(100, s.frames);
        assertEquals(1040.0, s.durationMs, 1e-9);
        assertEquals(100 / 1.04, s.avgFps, 1e-9);
        assertEquals(20.0, s.onePercentLowFps, 1e-9);     // slowest 1 % = the one 50 ms frame
        assertEquals(10.0, s.medianFrameMs, 1e-9);
        assertEquals(10.0, s.p99FrameMs, 1e-9);           // nearest rank 99 of 100
        assertEquals(50.0, s.maxFrameMs, 1e-9);
        assertEquals(1.0, s.focusShare, 1e-9);
    }

    @Test void median_of_an_even_count_is_the_mean_of_the_two_middle_frames() {
        BenchStats s = BenchStats.of(series(4, 1, 3, 2), 4, 10 * MS);
        assertEquals(2.5, s.medianFrameMs, 1e-9);
        assertEquals(4.0, s.p99FrameMs, 1e-9);
        assertEquals(4000.0 / 10.0, s.avgFps, 1e-9);
    }

    @Test void only_the_first_count_entries_count() {
        long[] f = series(10, 10, 10, 999);
        BenchStats s = BenchStats.of(f, 3, 30 * MS);
        assertEquals(3, s.frames);
        assertEquals(10.0, s.maxFrameMs, 1e-9);
        assertEquals(30.0, s.durationMs, 1e-9);
        assertEquals(999 * MS, f[3], "the input is not changed");
    }

    /** 1000 frames, ten of them 40 ms and spread out: the 1 % low is 1000 / 40 = 25 FPS. */
    @Test void one_percent_low_uses_slowest_frames() {
        long[] f = new long[1000];
        Arrays.fill(f, 10 * MS);
        for (int i = 0; i < 10; i++) {
            f[i * 97 + 5] = 40 * MS;
        }
        f[500] = 39 * MS;                                  // the eleventh slowest: not part of the 1 %
        assertEquals(25.0, BenchStats.of(f, 1000, 0).onePercentLowFps, 1e-9);
        // 1001 frames: the slowest 1 % rounds up to eleven frames (10 x 40 ms and 39 ms).
        long[] g = Arrays.copyOf(f, 1001);
        g[1000] = 10 * MS;
        assertEquals(1000.0 / (439.0 / 11.0), BenchStats.of(g, 1001, 0).onePercentLowFps, 1e-9);
    }

    @Test void unfocused_share_is_focused_time_over_measured_time() {
        BenchStats s = BenchStats.of(series(10, 10, 10, 10), 4, 30 * MS);
        assertEquals(0.75, s.focusShare, 1e-9);
    }

    @Test void no_frames_gives_zeros_not_nan() {
        BenchStats s = BenchStats.of(new long[4], 0, 0);
        assertEquals(0, s.frames);
        assertEquals(0.0, s.avgFps, 0.0);
        assertEquals(0.0, s.onePercentLowFps, 0.0);
        assertEquals(0.0, s.medianFrameMs, 0.0);
        assertEquals(0.0, s.focusShare, 0.0);
    }
}
