package io.github.clemensjl.hengst.mod.common;

import static java.nio.charset.StandardCharsets.UTF_8;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.bench.BenchConfig;
import io.github.clemensjl.hengst.mod.common.bench.BenchControl;
import io.github.clemensjl.hengst.mod.common.bench.BenchRun;
import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.hud.HudModule;
import io.github.clemensjl.hengst.mod.common.hud.HudRenderer;
import io.github.clemensjl.hengst.mod.common.hud.modules.FpsModule;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.testutil.CountingCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Instant;
import java.time.ZoneOffset;
import java.util.ArrayList;
import java.util.Arrays;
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

    private static final String PLAYER_PROFILE = "{\"schema\":1,\"modules\":{"
            + "\"fps\":{\"enabled\":false},"
            + "\"clock\":{\"enabled\":true,\"anchor\":\"TOP_LEFT\",\"x\":40,\"y\":40}}}";

    private Path playerProfile() {
        return dir.resolve("hengst").resolve("profiles").resolve("default.json");
    }

    private HengstCore startWithPlayerProfile(FakePlatform platform, FakeTime time) throws Exception {
        Files.createDirectories(playerProfile().getParent());
        Files.write(playerProfile(), PLAYER_PROFILE.getBytes(UTF_8));
        return HengstCore.start(platform, time, Clock.fixed(Instant.parse("2026-12-05T10:00:00Z"), ZoneOffset.UTC));
    }

    private static List<String> ids(HudRenderer r) {
        List<String> ids = new ArrayList<>();
        for (HudModule m : r.activeModules()) {
            ids.add(m.id());
        }
        return ids;
    }

    private static BenchConfig config(Path result, BenchConfig.Hud hud) {
        return new BenchConfig("w", 1, 1, 1, 6.0, 0.0, result, false, hud, 300);
    }

    @Test void default_case_draws_the_four_m0_modules_from_a_memory_profile() throws Exception {
        FakePlatform platform = new FakePlatform(dir);
        platform.inWorld = true;
        FakeTime time = new FakeTime();
        HengstCore core = startWithPlayerProfile(platform, time);
        assertEquals(Collections.singletonList("clock"), ids(core.renderer()), "the player's own HUD");

        core.attachBenchForTest(new Control(), config(dir.resolve("r.json"), BenchConfig.Hud.DEFAULT));
        HudRenderer hud = core.benchHudForTest();
        assertNotNull(hud);
        assertEquals(Arrays.asList("fps", "cps", "keystrokes", "coordinates"), ids(hud));
        for (int i = 0; i < hud.activeCount(); i++) {
            HudModule m = hud.activeModules()[i];
            ModuleConfig c = hud.activeConfigs()[i];
            assertEquals(m.defaultAnchor(), c.anchor(), m.id());
            assertEquals(m.defaultOffsetX(), c.offsetX(), m.id());
            assertEquals(m.defaultOffsetY(), c.offsetY(), m.id());
            assertEquals(1.0f, c.scale(), 0f, m.id());
        }

        CountingCanvas canvas = new CountingCanvas();
        for (int i = 0; i < 3; i++) {
            time.advanceMillis(50);
            core.onClientTick();
            core.onFrame();
            core.onHudRender(canvas, 0f);
        }
        assertEquals(3 * 4, canvas.pushes, "the four modules are drawn every frame, the player's clock is not");
        assertTrue(canvas.texts > 0);
    }

    @Test void all_case_draws_every_hud_module_of_the_version() throws Exception {
        FakePlatform platform = new FakePlatform(dir);
        platform.version = GameVersion.V26_3;
        FakeTime time = new FakeTime();
        HengstCore core = startWithPlayerProfile(platform, time);
        core.attachBenchForTest(new Control(), config(dir.resolve("r.json"), BenchConfig.Hud.ALL));
        List<String> expected = new ArrayList<>();
        for (Feature f : core.registry().supportedOn(GameVersion.V26_3)) {
            if (f instanceof HudModule) {
                expected.add(f.id());
            }
        }
        assertTrue(expected.size() >= 11, expected.toString());
        assertEquals(expected, ids(core.benchHudForTest()));
    }

    @Test void off_case_has_no_bench_hud_and_ticks_no_module() throws Exception {
        FakePlatform platform = new FakePlatform(dir);
        platform.inWorld = true;
        FakeTime time = new FakeTime();
        HengstCore core = startWithPlayerProfile(platform, time);
        core.attachBenchForTest(new Control(), config(dir.resolve("r.json"), BenchConfig.Hud.OFF));
        assertNull(core.benchHudForTest());
        CountingCanvas canvas = new CountingCanvas();
        for (int i = 0; i < 3; i++) {
            time.advanceMillis(50);
            core.onClientTick();
            core.onFrame();
            core.onHudRender(canvas, 0f);
        }
        assertEquals(0, canvas.pushes);
    }

    @Test void bench_never_reads_or_writes_the_player_profile() throws Exception {
        FakePlatform platform = new FakePlatform(dir);
        platform.inWorld = true;
        FakeTime time = new FakeTime();
        HengstCore core = startWithPlayerProfile(platform, time);
        // Changed on disk after the start: a bench that read the file would pick this up.
        String changed = "{\"schema\":1,\"modules\":{\"fps\":{\"enabled\":true,\"anchor\":\"CENTER\",\"x\":7,\"y\":7}}}";
        Files.write(playerProfile(), changed.getBytes(UTF_8));

        Control control = new Control();
        Path result = dir.resolve("result.json");
        core.attachBenchForTest(control, config(result, BenchConfig.Hud.DEFAULT));
        HudRenderer hud = core.benchHudForTest();
        assertEquals(new FpsModule().defaultAnchor(), hud.activeConfigs()[0].anchor());
        CountingCanvas canvas = new CountingCanvas();
        for (int i = 0; i < 100; i++) {
            for (int f = 0; f < 5; f++) {
                time.advanceMillis(10);
                core.onFrame();
                core.onHudRender(canvas, 0f);
            }
            core.onClientTick();
        }
        assertEquals(BenchRun.Phase.DONE, core.benchForTest().phase());
        assertEquals(changed, new String(Files.readAllBytes(playerProfile()), UTF_8), "the profile file is untouched");
        assertFalse(core.activeProfile().module("fps").enabled(), "the loaded player profile is unchanged");
        assertTrue(core.activeProfile().module("clock").enabled());
        assertEquals(40, core.activeProfile().module("clock").offsetX());
        assertEquals(Collections.singletonList("clock"), ids(core.renderer()));
        try (java.util.stream.Stream<Path> files = Files.list(playerProfile().getParent())) {
            assertEquals(1, files.count(), "no other profile file was written");
        }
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
