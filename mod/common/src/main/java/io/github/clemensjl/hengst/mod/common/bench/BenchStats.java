package io.github.clemensjl.hengst.mod.common.bench;

import java.util.Arrays;

/**
 * Statistics of one measurement. Cold path: computed once at the end (sorts a copy of the frame times).
 *
 * <ul>
 * <li>{@code avgFps}: frames divided by the measured time (sum of the frame times).</li>
 * <li>{@code onePercentLowFps}: 1000 divided by the mean, in milliseconds, of the slowest 1 % of the frame times
 * (rounded up to whole frames, at least one).</li>
 * <li>{@code medianFrameMs}: median frame time (mean of the two middle ones for an even count).</li>
 * <li>{@code p99FrameMs}: 99th percentile by nearest rank (the frame at rank ceil(0.99 n)).</li>
 * <li>{@code focusShare}: share of the measured time in which the game window had the focus.</li>
 * </ul>
 * With no frames every value is 0.
 */
public final class BenchStats {
    private static final double NANOS_PER_MS = 1_000_000.0;

    public final int frames;
    public final double durationMs;
    public final double avgFps;
    public final double onePercentLowFps;
    public final double medianFrameMs;
    public final double p99FrameMs;
    public final double maxFrameMs;
    public final double focusShare;

    private BenchStats(int frames, double durationMs, double avgFps, double onePercentLowFps, double medianFrameMs,
            double p99FrameMs, double maxFrameMs, double focusShare) {
        this.frames = frames;
        this.durationMs = durationMs;
        this.avgFps = avgFps;
        this.onePercentLowFps = onePercentLowFps;
        this.medianFrameMs = medianFrameMs;
        this.p99FrameMs = p99FrameMs;
        this.maxFrameMs = maxFrameMs;
        this.focusShare = focusShare;
    }

    /** From the first {@code count} frame times (nanoseconds) and the focused part of their sum. */
    public static BenchStats of(long[] frameNanos, int count, long focusedNanos) {
        if (count <= 0) {
            return new BenchStats(0, 0, 0, 0, 0, 0, 0, 0);
        }
        long[] sorted = Arrays.copyOf(frameNanos, count);
        Arrays.sort(sorted);
        long total = 0;
        for (int i = 0; i < count; i++) {
            total += sorted[i];
        }
        double durationMs = total / NANOS_PER_MS;
        double avgFps = total == 0 ? 0 : count * 1000.0 / durationMs;
        int slow = (count + 99) / 100;
        long slowSum = 0;
        for (int i = count - slow; i < count; i++) {
            slowSum += sorted[i];
        }
        double slowMeanMs = slowSum / NANOS_PER_MS / slow;
        double low = slowMeanMs == 0 ? 0 : 1000.0 / slowMeanMs;
        double median = (count & 1) == 1
                ? sorted[count / 2] / NANOS_PER_MS
                : (sorted[count / 2 - 1] + sorted[count / 2]) / 2.0 / NANOS_PER_MS;
        // ceil(0.99 n) in integers (0.99 has no exact double).
        int p99Rank = (int) ((99L * count + 99) / 100);
        double p99 = sorted[p99Rank - 1] / NANOS_PER_MS;
        double max = sorted[count - 1] / NANOS_PER_MS;
        double focus = total == 0 ? 0 : Math.min(1.0, (double) focusedNanos / total);
        return new BenchStats(count, durationMs, avgFps, low, median, p99, max, focus);
    }
}
