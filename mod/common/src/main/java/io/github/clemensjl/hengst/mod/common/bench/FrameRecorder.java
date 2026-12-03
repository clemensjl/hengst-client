package io.github.clemensjl.hengst.mod.common.bench;

/**
 * Frame times of one measurement in a preallocated array. {@link #begin} allocates the array once (the first time);
 * {@link #onFrame} and {@link #setFocused} allocate nothing. Client thread only.
 */
public final class FrameRecorder {
    /** Frames one measurement can hold: 600 s at 1000 FPS, or 60 s at 10000 FPS (4.8 MB). */
    public static final int CAPACITY = 600_000;

    private final int capacity;
    private long[] frames;
    private int count;
    private long last;
    private long totalNanos;
    private long focusedNanos;
    private boolean focusedNow;
    private boolean overflowed;
    private boolean recording;

    public FrameRecorder() {
        this(CAPACITY);
    }

    FrameRecorder(int capacity) {
        this.capacity = capacity;
    }

    /** Starts recording at {@code now}; the first frame time is measured from here. */
    public void begin(long now, boolean focused) {
        if (frames == null) {
            frames = new long[capacity];
        }
        count = 0;
        totalNanos = 0;
        focusedNanos = 0;
        overflowed = false;
        last = now;
        focusedNow = focused;
        recording = true;
    }

    /** Once per rendered frame: the time since the previous frame, counted as focused if the window had the focus. */
    public void onFrame(long now) {
        if (!recording) {
            return;
        }
        long dt = now - last;
        last = now;
        if (count >= capacity) {
            overflowed = true;
            return;
        }
        frames[count++] = dt;
        totalNanos += dt;
        if (focusedNow) {
            focusedNanos += dt;
        }
    }

    /** The focus from now on (read once per tick). */
    public void setFocused(boolean focused) {
        focusedNow = focused;
    }

    public void end() {
        recording = false;
    }

    public boolean recording() {
        return recording;
    }

    /** The frame times in nanoseconds; only the first {@link #count()} entries are valid. Null before {@link #begin}. */
    public long[] frames() {
        return frames;
    }

    public int count() {
        return count;
    }

    public long totalNanos() {
        return totalNanos;
    }

    public long focusedNanos() {
        return focusedNanos;
    }

    /** More frames came than the array holds; those and their time are not counted. */
    public boolean overflowed() {
        return overflowed;
    }
}
