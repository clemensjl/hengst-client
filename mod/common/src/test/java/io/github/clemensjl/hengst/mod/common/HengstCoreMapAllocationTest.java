package io.github.clemensjl.hengst.mod.common;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.platform.MapView;
import io.github.clemensjl.hengst.mod.common.testutil.CountingCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import java.lang.management.ManagementFactory;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Instant;
import java.time.ZoneOffset;
import java.util.List;
import org.junit.jupiter.api.Tag;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/**
 * Spec 8.8 for M8: with waypoints (a marker in view) and the minimap on, frames and ticks allocate nothing through the
 * core, also while the minimap shifts and uploads. Runs with -Xint.
 */
@Tag("interpreted")
class HengstCoreMapAllocationTest {
    private static final com.sun.management.ThreadMXBean MX =
            (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
    private static final int FRAMES = 3000;
    private static final int TICKS = 200;

    @TempDir Path dir;

    private static long allocated() {
        return MX.getThreadAllocatedBytes(Thread.currentThread().getId());
    }

    private static int keyIndex(HengstCore core, String id) {
        List<KeySpec> keys = core.keySpecs();
        for (int i = 0; i < keys.size(); i++) if (keys.get(i).id().equals(id)) return i;
        throw new AssertionError("no key " + id);
    }

    @Test void frames_and_ticks_with_markers_and_minimap_allocate_nothing() {
        FakePlatform platform = new FakePlatform(dir);
        platform.inWorld = true;
        platform.worldIdentity = new Object();
        platform.serverAddress = "mc.example.net";
        platform.map = (x, z) -> MapView.pack(64 + (z & 3), 0x7FB238);
        FakeTime time = new FakeTime();
        time.now = 100_000_000_000L;
        HengstCore core = HengstCore.start(platform, time,
                Clock.fixed(Instant.parse("2026-12-06T10:15:30Z"), ZoneOffset.UTC));
        core.useDirectIoForTest();
        core.onClientTick();
        // only M8: the first-start modules (coordinates builds a new text when x changes) are off
        for (String id : new String[] {"fps", "cps", "keystrokes", "coordinates"}) {
            core.activeProfile().module(id).setEnabled(false);
        }
        core.activeProfile().module("waypoints").setEnabled(true);
        core.activeProfile().module("minimap").setEnabled(true);
        core.applyConfigForTest();
        core.onClientTick();
        core.onFeatureKey(keyIndex(core, "waypoints.add"), true);
        core.onFeatureKey(keyIndex(core, "waypoints.add"), false);
        assertEquals(1, core.waypoints().points().size());
        platform.playerZ = -20; // the point is 20 blocks ahead
        CountingCanvas c = new CountingCanvas();
        for (int i = 0; i < 2 * TICKS; i++) core.onClientTick(); // first scans, the delayed save, the labels
        for (int i = 0; i < FRAMES; i++) {
            core.onFrame();
            core.onHudRender(c, 0f);
        }

        int texts = c.texts;
        int images = c.images;
        long before = allocated();
        for (int i = 0; i < FRAMES; i++) {
            core.onFrame();
            core.onHudRender(c, 0f);
        }
        long frames = allocated() - before;
        assertEquals(0, frames, frames + " bytes in " + FRAMES + " frames");
        assertTrue(c.texts > texts && c.images > images, "the marker and the minimap were drawn");

        // stepping between x 0 and 1 keeps the marker's distance (point at x 0.5) and shifts the map every tick
        for (int i = 0; i < TICKS; i++) {
            platform.playerX = i & 1;
            core.onClientTick();
        }
        int uploads = platform.images.get(0).uploads;
        before = allocated();
        for (int i = 0; i < TICKS; i++) {
            platform.playerX = i & 1;
            core.onClientTick();
        }
        long ticks = allocated() - before;
        assertEquals(0, ticks, ticks + " bytes in " + TICKS + " ticks");
        assertTrue(platform.images.get(0).uploads > uploads, "the minimap kept shifting and uploading");
    }
}
