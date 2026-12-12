package io.github.clemensjl.hengst.mod.common.bench;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.testutil.CountingCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import io.github.clemensjl.hengst.mod.common.testutil.FakeWallClock;
import java.lang.management.ManagementFactory;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import org.junit.jupiter.api.Tag;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** Allocation of the measuring mode, exact under -Xint (see HengstCoreAllocationTest). */
@Tag("interpreted")
class BenchAllocationTest {
    private static final com.sun.management.ThreadMXBean MX =
            (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();

    @TempDir Path dir;

    private static long allocated() {
        return MX.getThreadAllocatedBytes(Thread.currentThread().getId());
    }

    /**
     * Without -Dhengst.bench the mode is off: attaching does nothing (no config is read, the control is never asked),
     * and the core's frame, HUD and tick hooks allocate nothing.
     */
    @Test void inactive_without_property_allocates_nothing() {
        assertNull(System.getProperty(BenchConfig.PROPERTY), "the test JVM runs without the property");
        assertFalse(BenchRun.ACTIVE);
        FakePlatform platform = new FakePlatform(dir);
        FakeTime time = new FakeTime();
        HengstCore core = HengstCore.start(platform, time);
        FakeBenchControl control = new FakeBenchControl() {
            @Override public boolean titleScreenShown() { throw new AssertionError("asked while inactive"); }
        };
        core.attachBench(control);
        assertNull(core.benchForTest());
        assertTrue(control.calls.isEmpty());
        assertTrue(platform.warnings.isEmpty(), platform.warnings.toString());

        platform.inWorld = true;
        CountingCanvas canvas = new CountingCanvas();
        for (int i = 0; i < 3000; i++) {
            time.advanceMillis(5);
            core.onClientTick();
            core.onFrame();
            core.onHudRender(canvas, 0f);
        }
        long before = allocated();
        for (int i = 0; i < 20000; i++) {
            time.advanceMillis(5);
            core.onFrame();
            core.onHudRender(canvas, 0f);
            if ((i & 7) == 0) {
                core.onClientTick();
            }
        }
        long bytes = allocated() - before;
        assertEquals(0, bytes, "inactive measuring mode: hooks allocated " + bytes + " bytes");
        assertTrue(canvas.texts > 0, "the HUD is drawn as usual");
    }

    @Test void recorder_allocates_nothing_per_frame() {
        FrameRecorder r = new FrameRecorder(300_000);
        r.begin(0, true);
        long t = 0;
        for (int i = 0; i < 1000; i++) {
            t += 7_000_000L;
            r.onFrame(t);
        }
        long before = allocated();
        for (int i = 0; i < 200_000; i++) {
            t += 7_000_000L + (i & 3);
            r.onFrame(t);
            if ((i & 15) == 0) {
                r.setFocused((i & 32) == 0);
            }
        }
        long bytes = allocated() - before;
        assertEquals(0, bytes, "recorder allocated " + bytes + " bytes");
        assertEquals(201_000, r.count());
    }

    /** While measuring, a run's frame and tick (turning the view, reading focus and state) allocate nothing. */
    @Test void measuring_run_allocates_nothing_per_frame_and_tick() {
        FakePlatform game = new FakePlatform(dir);
        game.inWorld = true;
        FakeTime time = new FakeTime();
        FakeBenchControl control = new FakeBenchControl();
        List<String> log = new ArrayList<>();
        BenchRun run = new BenchRun(new BenchConfig("w", 1, 1, 600, 6.0, 0.0, dir.resolve("r.json"), false), control,
                game, GameVersion.V26_3, time, new FakeWallClock(), log::add);
        for (int i = 0; i < 40; i++) {
            time.advanceMillis(50);
            run.onFrame();
            run.tick();
        }
        assertEquals(BenchRun.Phase.MEASURE, run.phase());
        for (int i = 0; i < 2000; i++) {
            time.advanceMillis(10);
            run.onFrame();
            if ((i % 5) == 0) {
                run.tick();
            }
        }
        long before = allocated();
        for (int i = 0; i < 20000; i++) {
            time.advanceMillis(10);
            run.onFrame();
            if ((i % 5) == 0) {
                run.tick();
            }
        }
        long bytes = allocated() - before;
        assertEquals(BenchRun.Phase.MEASURE, run.phase());
        assertEquals(0, bytes, "measuring allocated " + bytes + " bytes");
    }

    /**
     * The measured case "default": the core's frame, HUD and tick hooks with the four modules drawn from the bench
     * profile and the run measuring allocate nothing once the texts are built.
     */
    @Test void frame_path_allocates_nothing_with_default_hud() {
        FakePlatform platform = new FakePlatform(dir);
        platform.inWorld = true;
        FakeTime time = new FakeTime();
        HengstCore core = HengstCore.start(platform, time);
        FakeBenchControl control = new FakeBenchControl();
        core.attachBenchForTest(control, new BenchConfig("w", 1, 1, 600, 6.0, 0.0, dir.resolve("r.json"), false,
                BenchConfig.Hud.DEFAULT, 300));
        CountingCanvas canvas = new CountingCanvas();
        for (int i = 0; i < 3000; i++) {
            time.advanceMillis(10);
            core.onFrame();
            core.onHudRender(canvas, 0f);
            if ((i % 5) == 0) {
                core.onClientTick();
            }
        }
        assertEquals(BenchRun.Phase.MEASURE, core.benchForTest().phase());
        int textsBefore = canvas.texts;
        long before = allocated();
        for (int i = 0; i < 20000; i++) {
            time.advanceMillis(10);
            core.onFrame();
            core.onHudRender(canvas, 0f);
            if ((i % 5) == 0) {
                core.onClientTick();
            }
        }
        long bytes = allocated() - before;
        assertEquals(BenchRun.Phase.MEASURE, core.benchForTest().phase());
        assertTrue(canvas.texts > textsBefore, "the default HUD is drawn while measuring");
        assertEquals(0, bytes, "default HUD while measuring allocated " + bytes + " bytes");
    }
}
