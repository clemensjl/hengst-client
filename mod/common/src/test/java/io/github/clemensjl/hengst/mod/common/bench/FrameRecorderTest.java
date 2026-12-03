package io.github.clemensjl.hengst.mod.common.bench;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.util.Arrays;
import org.junit.jupiter.api.Test;

class FrameRecorderTest {
    private static final long MS = 1_000_000L;

    @Test void nothing_is_allocated_or_recorded_before_begin() {
        FrameRecorder r = new FrameRecorder(8);
        r.onFrame(5 * MS);
        r.onFrame(9 * MS);
        assertNull(r.frames());
        assertEquals(0, r.count());
        assertFalse(r.recording());
    }

    @Test void records_the_distance_between_frames_from_begin_on() {
        FrameRecorder r = new FrameRecorder(8);
        r.begin(100 * MS, true);
        r.onFrame(110 * MS);
        r.onFrame(125 * MS);
        r.onFrame(126 * MS);
        r.end();
        r.onFrame(500 * MS);                               // after end: ignored
        assertEquals(3, r.count());
        assertArrayEquals(new long[] {10 * MS, 15 * MS, 1 * MS}, Arrays.copyOf(r.frames(), 3));
        assertEquals(26 * MS, r.totalNanos());
        assertEquals(26 * MS, r.focusedNanos());
    }

    @Test void unfocused_time_is_counted() {
        FrameRecorder r = new FrameRecorder(8);
        r.begin(0, true);
        r.onFrame(10 * MS);                                // focused
        r.setFocused(false);
        r.onFrame(30 * MS);                                // 20 ms without focus
        r.onFrame(35 * MS);                                // 5 ms without focus
        r.setFocused(true);
        r.onFrame(45 * MS);                                // focused again
        assertEquals(45 * MS, r.totalNanos());
        assertEquals(20 * MS, r.focusedNanos());
        BenchStats s = BenchStats.of(r.frames(), r.count(), r.focusedNanos());
        assertEquals(20.0 / 45.0, s.focusShare, 1e-9);
    }

    @Test void a_full_buffer_stops_recording_and_is_reported() {
        FrameRecorder r = new FrameRecorder(2);
        r.begin(0, true);
        r.onFrame(10 * MS);
        r.onFrame(20 * MS);
        assertFalse(r.overflowed());
        r.onFrame(30 * MS);
        assertTrue(r.overflowed());
        assertEquals(2, r.count());
        assertEquals(20 * MS, r.totalNanos(), "time after the overflow is not counted");
    }

    @Test void the_buffer_is_allocated_once_with_the_fixed_capacity() {
        FrameRecorder r = new FrameRecorder();
        r.begin(0, true);
        long[] first = r.frames();
        assertEquals(FrameRecorder.CAPACITY, first.length);
        assertEquals(600_000, FrameRecorder.CAPACITY);
        r.end();
        r.begin(0, true);
        assertSame(first, r.frames());
        assertEquals(0, r.count());
    }
}
