package io.github.clemensjl.hengst.mod.common;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.bench.BenchConfig;
import io.github.clemensjl.hengst.mod.common.bench.BenchControl;
import io.github.clemensjl.hengst.mod.common.bench.BenchRun;
import io.github.clemensjl.hengst.mod.common.testutil.CountingCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Instant;
import java.time.ZoneOffset;
import java.util.Collections;
import java.util.List;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** The core's wiring of an attached measuring run: frames and ticks reach it, the HUD stays off. */
class HengstCoreBenchTest {
    @TempDir Path dir;

    private static final class Control implements BenchControl {
        int stops;
        RuntimeException failure;

        @Override public boolean titleScreenShown() { return false; }
        @Override public void openOrCreateWorld(String name, long seed) {}
        @Override public List<String> setupCommands() { return Collections.emptyList(); }
        @Override public void runServerCommand(String command) {}
        @Override public void setView(float yaw, float pitch) {
            if (failure != null) {
                throw failure;
            }
        }
        @Override public boolean windowFocused() { return true; }
        @Override public boolean playerAlive() { return true; }
        @Override public String glRenderer() { return "gpu"; }
        @Override public int loadedModCount() { return 1; }
        @Override public void stopGame() { stops++; }
    }

    @Test void an_attached_run_gets_frames_and_ticks_and_the_hud_is_not_drawn() throws Exception {
        FakePlatform platform = new FakePlatform(dir);
        platform.inWorld = true;
        FakeTime time = new FakeTime();
        HengstCore core = HengstCore.start(platform, time,
                Clock.fixed(Instant.parse("2026-12-03T10:00:00Z"), ZoneOffset.UTC));
        Control control = new Control();
        Path result = dir.resolve("result.json");
        core.attachBenchForTest(control, new BenchConfig("w", 1, 1, 1, 6.0, 0.0, result, false));
        BenchRun run = core.benchForTest();
        assertNotNull(run);
        CountingCanvas canvas = new CountingCanvas();
        for (int i = 0; i < 60; i++) {
            for (int f = 0; f < 5; f++) {
                time.advanceMillis(10);
                core.onFrame();
                core.onHudRender(canvas, 0f);
            }
            core.onClientTick();
        }
        assertEquals(BenchRun.Phase.DONE, run.phase());
        assertEquals(1, control.stops);
        assertTrue(Files.isRegularFile(result));
        assertTrue(new String(Files.readAllBytes(result), "UTF-8").contains("\"frames\": 100"));
        assertEquals(0, canvas.texts, "no HUD module is drawn while measuring");
    }

    @Test void a_failing_run_is_logged_once_and_the_rest_of_the_tick_goes_on() {
        FakePlatform platform = new FakePlatform(dir);
        platform.inWorld = true;
        FakeTime time = new FakeTime();
        HengstCore core = HengstCore.start(platform, time,
                Clock.fixed(Instant.parse("2026-12-03T10:00:00Z"), ZoneOffset.UTC));
        Control control = new Control();
        control.failure = new IllegalStateException("no player");
        core.attachBenchForTest(control, new BenchConfig("w", 1, 1, 1, 6.0, 0.0, dir.resolve("r.json"), false));
        for (int i = 0; i < 10; i++) {
            time.advanceMillis(50);
            core.onFrame();
            core.onClientTick();
        }
        long lines = platform.warnings.stream().filter(w -> w.contains("measuring mode")).count();
        assertEquals(1, lines, platform.warnings.toString());
    }
}
