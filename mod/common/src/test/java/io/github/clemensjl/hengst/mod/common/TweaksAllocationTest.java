package io.github.clemensjl.hengst.mod.common;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.feature.tweaks.TabPingTweak;
import io.github.clemensjl.hengst.mod.common.testutil.CountingCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import java.lang.management.ManagementFactory;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Instant;
import java.time.ZoneOffset;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Tag;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** The per-frame and per-tick paths of the vanilla tweaks (M2) allocate nothing in the steady state. Runs with -Xint. */
@Tag("interpreted")
class TweaksAllocationTest {
    private static final com.sun.management.ThreadMXBean MX =
            (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
    private static final int N = 20000;

    @TempDir Path dir;
    FakePlatform platform;
    FakeTime time;
    HengstCore core;
    CountingCanvas canvas = new CountingCanvas();

    @BeforeEach void setUp() {
        platform = new FakePlatform(dir);
        time = new FakeTime();
        core = HengstCore.start(platform, time, Clock.fixed(Instant.parse("2026-12-05T10:15:30Z"), ZoneOffset.UTC));
        platform.inWorld = true;
        platform.foodLevel = 17;
        platform.saturation = 4.8f;
    }

    private static long allocated() {
        return MX.getThreadAllocatedBytes(Thread.currentThread().getId());
    }

    private void enable(String id, String key, Object value) {
        core.activeProfile().module(id).setEnabled(true);
        if (key != null) core.activeProfile().module(id).setOption(key, value);
        core.applyConfigForTest();
    }

    @Test void saturation_tick_and_render_allocate_nothing_in_both_styles() {
        for (String style : new String[] {"text", "bar"}) {
            enable("saturation", "style", style);
            for (int i = 0; i < 3000; i++) { core.onClientTick(); core.onSaturationRender(canvas); }
            long before = allocated();
            for (int i = 0; i < N; i++) core.onSaturationRender(canvas);
            long frameBytes = allocated() - before;
            before = allocated();
            for (int i = 0; i < N; i++) core.onClientTick();
            long tickBytes = allocated() - before;
            assertEquals(0, frameBytes, style + ": render allocated " + frameBytes + " bytes in " + N + " frames");
            assertEquals(0, tickBytes, style + ": tick allocated " + tickBytes + " bytes in " + N + " ticks");
        }
        assertTrue(canvas.texts > 0 && canvas.fills > 0);
    }

    @Test void a_new_saturation_value_costs_at_most_one_string() {
        enable("saturation", null, null);
        for (int i = 0; i < 3000; i++) core.onClientTick();
        platform.saturation = 12.3f;
        long before = allocated();
        core.onClientTick();
        long bytes = allocated() - before;
        // "12.3": a String (24 bytes) and its byte[4] (24 bytes) plus the builder's work; a second String would add 48
        assertTrue(bytes > 0 && bytes <= 160, "one change allocated " + bytes + " bytes");
    }

    @Test void the_crosshair_hook_allocates_nothing_for_every_shape_with_outline() {
        for (String shape : new String[] {"cross", "dot", "cross_dot", "circle"}) {
            enable("crosshair", "shape", shape);
            core.activeProfile().module("crosshair").setOption("length", 10);
            core.activeProfile().module("crosshair").setOption("gap", 8);
            core.applyConfigForTest();
            for (int i = 0; i < 3000; i++) { core.onClientTick(); core.onCrosshairRender(canvas); }
            int fills = canvas.fills;
            long before = allocated();
            for (int i = 0; i < N; i++) core.onCrosshairRender(canvas);
            long bytes = allocated() - before;
            assertEquals(0, bytes, shape + ": crosshair allocated " + bytes + " bytes in " + N + " frames");
            assertTrue(canvas.fills > fills);
        }
    }

    @Test void tab_ping_text_and_colour_allocate_nothing_once_the_values_were_seen() {
        enable("tab_ping", null, null);
        TabPingTweak tab = core.tabPingTweak();
        int sum = 0;
        for (int round = 0; round < 3; round++) {
            for (int ping = -5; ping < 400; ping++) sum += tab.text(ping).length() + tab.colour(ping);
        }
        long before = allocated();
        for (int i = 0; i < N; i++) {
            int ping = i % 405 - 5;
            sum += tab.text(ping).length() + tab.colour(ping);
        }
        long bytes = allocated() - before;
        assertEquals(0, bytes, "tab ping allocated " + bytes + " bytes in " + N + " lookups");
        assertTrue(sum != 0);
    }
}
