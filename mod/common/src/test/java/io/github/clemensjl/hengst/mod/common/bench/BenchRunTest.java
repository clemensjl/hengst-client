package io.github.clemensjl.hengst.mod.common.bench;

import static java.nio.charset.StandardCharsets.UTF_8;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.json.Json;
import io.github.clemensjl.hengst.mod.common.json.JsonObjects;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class BenchRunTest {
    @TempDir Path dir;
    final FakeBenchControl control = new FakeBenchControl();
    final FakeTime time = new FakeTime();
    final List<String> log = new ArrayList<>();
    FakePlatform game;
    BenchRun run;

    @BeforeEach void setUp() {
        game = new FakePlatform(dir);
        game.version = GameVersion.V1_21_11;
        time.now = 1_000_000_000_000L;
    }

    private BenchConfig config(int warmup, int measure, double degreesPerSecond) {
        return new BenchConfig("hengst-bench", 7L, warmup, measure, degreesPerSecond, 10.0,
                dir.resolve("out").resolve("result.json"), false);
    }

    private void start(BenchConfig c) {
        run = new BenchRun(c, control, game, GameVersion.V1_21_11, time, log::add);
    }

    /** One client tick (50 ms) with five rendered frames of 10 ms before it. */
    private void tick() {
        for (int i = 0; i < 5; i++) {
            time.advanceMillis(10);
            run.onFrame();
        }
        run.tick();
    }

    private void ticks(int n) {
        for (int i = 0; i < n; i++) {
            tick();
        }
    }

    private Map<String, Object> result() throws Exception {
        return JsonObjects.object(Json.parse(new String(Files.readAllBytes(dir.resolve("out").resolve("result.json")), UTF_8)));
    }

    @SuppressWarnings("unchecked")
    private static List<Object> list(Map<String, Object> m, String key) {
        return (List<Object>) m.get(key);
    }

    @Test void state_machine_sequence_with_fake_control() throws Exception {
        start(config(2, 3, 6.0));
        ticks(3);
        assertEquals(BenchRun.Phase.WAIT_TITLE, run.phase());
        assertTrue(control.calls.isEmpty(), "nothing before the title screen");

        control.title = true;
        ticks(4);
        assertEquals(BenchRun.Phase.OPENING, run.phase());
        assertEquals(Collections.singletonList("open hengst-bench 7"), control.calls, "opened once");

        game.inWorld = true;
        game.screenOpen = true;                            // loading screen
        tick();
        assertEquals(BenchRun.Phase.OPENING, run.phase());
        game.screenOpen = false;
        control.title = false;
        tick();                                            // enters the world: commands, then warm-up
        assertEquals(BenchRun.Phase.WARMUP, run.phase());
        assertEquals(Arrays.asList("open hengst-bench 7", "command time set 6000", "command weather clear"),
                control.calls);
        assertEquals(1, control.views);
        assertEquals(0.3f, control.yaw, 1e-4f);            // 6 degrees per second = 0.3 per tick
        assertEquals(10.0f, control.pitch, 0f);

        ticks(39);
        assertEquals(BenchRun.Phase.WARMUP, run.phase());
        control.onStop = () -> assertTrue(Files.exists(dir.resolve("out").resolve("result.json")),
                "the result is written before the game is stopped");
        tick();                                            // 2 s after entering: measuring starts
        assertEquals(BenchRun.Phase.MEASURE, run.phase());
        ticks(59);
        assertEquals(BenchRun.Phase.MEASURE, run.phase());
        tick();                                            // 3 s of measuring
        assertEquals(BenchRun.Phase.DONE, run.phase());
        assertEquals("stop", control.calls.get(control.calls.size() - 1));
        assertEquals(101, control.views);
        assertEquals((float) (101 * 0.3), control.yaw, 1e-3f);

        Map<String, Object> r = result();
        assertEquals(1L, r.get("schema"));
        assertEquals(Boolean.TRUE, r.get("valid"));
        assertEquals(Collections.emptyList(), r.get("problems"));
        assertEquals(300L, r.get("frames"));
        assertEquals(3000.0, ((Number) r.get("durationMs")).doubleValue(), 1e-6);
        assertEquals(100.0, ((Number) r.get("avgFps")).doubleValue(), 1e-6);
        assertEquals(100.0, ((Number) r.get("onePercentLowFps")).doubleValue(), 1e-6);
        assertEquals(10.0, ((Number) r.get("medianFrameMs")).doubleValue(), 1e-6);
        assertEquals(10.0, ((Number) r.get("p99FrameMs")).doubleValue(), 1e-6);
        assertEquals(10.0, ((Number) r.get("maxFrameMs")).doubleValue(), 1e-6);
        assertEquals(1.0, ((Number) r.get("focusShare")).doubleValue(), 0.0);
        assertEquals("hengst-bench", r.get("world"));
        assertEquals(7L, r.get("seed"));
        assertEquals(Boolean.FALSE, r.get("firstRun"));
        assertEquals(2L, r.get("warmupSeconds"));
        assertEquals(3L, r.get("measureSeconds"));
        assertEquals("1.21.11", r.get("gameVersion"));
        assertEquals(System.getProperty("java.version"), r.get("javaVersion"));
        assertFalse(list(r, "gc").isEmpty());
        assertTrue(((Number) r.get("maxMemoryMb")).longValue() > 0);
        assertEquals(3L, r.get("modCount"));
        assertEquals("Test GPU/PCIe/SSE2", r.get("renderer"));

        int calls = control.calls.size();
        ticks(20);
        assertEquals(calls, control.calls.size(), "nothing after the end");
        assertTrue(log.stream().anyMatch(l -> l.contains("result written")), log.toString());
    }

    @Test void a_run_that_starts_in_a_world_uses_it() {
        game.inWorld = true;
        start(config(1, 1, 6.0));
        tick();
        assertEquals(BenchRun.Phase.WARMUP, run.phase());
        assertEquals(Arrays.asList("command time set 6000", "command weather clear"), control.calls);
    }

    /** Not wrapped: the game interpolates between ticks, a jump from 359.7 to 0 would sweep the view backwards. */
    @Test void the_view_turns_a_fixed_angle_per_tick_without_wrapping() {
        game.inWorld = true;
        start(config(10, 10, 360.0));                      // 18 degrees per tick
        ticks(21);
        assertEquals(378.0f, control.yaw, 1e-3f);
        start(config(10, 10, -6.0));
        tick();
        assertEquals(-0.3f, control.yaw, 1e-4f);
    }

    @Test void a_failing_open_is_not_retried_every_tick() {
        FakeBenchControl failing = new FakeBenchControl() {
            @Override public void openOrCreateWorld(String name, long seed) {
                calls.add("open");
                throw new IllegalStateException("no create button");
            }
        };
        failing.title = true;
        run = new BenchRun(config(1, 1, 6.0), failing, game, GameVersion.V1_21_11, time, log::add);
        try {
            tick();
        } catch (IllegalStateException expected) {
            // the core catches and logs it
        }
        ticks(5);
        assertEquals(Collections.singletonList("open"), failing.calls);
        assertEquals(BenchRun.Phase.OPENING, run.phase());
    }

    private void toMeasuring() {
        game.inWorld = true;
        start(config(1, 5, 6.0));
        ticks(21);
        assertEquals(BenchRun.Phase.MEASURE, run.phase());
    }

    @Test void unfocused_time_makes_the_run_invalid() throws Exception {
        toMeasuring();
        control.focused = false;
        ticks(10);                                         // the frames of the next tick count as unfocused
        control.focused = true;
        ticks(100);
        assertEquals(BenchRun.Phase.DONE, run.phase());
        Map<String, Object> r = result();
        assertEquals(Boolean.FALSE, r.get("valid"));
        assertEquals(Collections.singletonList("unfocused"), r.get("problems"));
        assertEquals(0.9, ((Number) r.get("focusShare")).doubleValue(), 1e-9);
    }

    @Test void leaving_the_world_ends_the_run_at_once() throws Exception {
        toMeasuring();
        ticks(5);
        game.inWorld = false;
        tick();
        assertEquals(BenchRun.Phase.DONE, run.phase());
        assertEquals("stop", control.calls.get(control.calls.size() - 1));
        Map<String, Object> r = result();
        assertEquals(Boolean.FALSE, r.get("valid"));
        assertEquals(Collections.singletonList("worldLeft"), r.get("problems"));
    }

    @Test void a_dead_player_ends_the_run_at_once() throws Exception {
        toMeasuring();
        control.alive = false;
        tick();
        assertEquals(BenchRun.Phase.DONE, run.phase());
        assertEquals(Collections.singletonList("playerDead"), result().get("problems"));
    }

    @Test void a_screen_during_the_measurement_is_reported() throws Exception {
        toMeasuring();
        game.screenOpen = true;
        tick();
        game.screenOpen = false;
        ticks(100);
        assertEquals(BenchRun.Phase.DONE, run.phase());
        assertEquals(Collections.singletonList("screenOpened"), result().get("problems"));
    }

    @Test void a_world_that_never_loads_ends_the_run_after_the_timeout() throws Exception {
        start(config(1, 1, 6.0));
        control.title = true;
        tick();
        assertEquals(BenchRun.Phase.OPENING, run.phase());
        time.now += BenchRun.LOAD_TIMEOUT_NANOS;
        tick();
        assertEquals(BenchRun.Phase.DONE, run.phase());
        Map<String, Object> r = result();
        assertEquals(Collections.singletonList("worldNotLoaded"), r.get("problems"));
        assertEquals(0L, r.get("frames"));
        assertEquals("stop", control.calls.get(control.calls.size() - 1));
    }

    @Test void a_result_that_cannot_be_written_is_logged_and_the_game_still_stops() throws Exception {
        Path target = dir.resolve("out").resolve("result.json");
        Files.createDirectories(target);
        Files.write(target.resolve("keep"), new byte[] {1});   // a non-empty directory cannot be replaced
        toMeasuring();
        ticks(100);
        assertEquals(BenchRun.Phase.DONE, run.phase());
        assertEquals("stop", control.calls.get(control.calls.size() - 1));
        assertTrue(log.stream().anyMatch(l -> l.contains("writing the result") && l.contains("failed")), log.toString());
    }
}
