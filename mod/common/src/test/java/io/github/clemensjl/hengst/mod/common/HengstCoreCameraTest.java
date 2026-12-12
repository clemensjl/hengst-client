package io.github.clemensjl.hengst.mod.common;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.hud.modules.ReachModule;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Instant;
import java.time.ZoneOffset;
import java.util.List;
import java.util.Set;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** The M4 hooks as the adapters use them: reach on attack, zoom, freelook, hitboxes and static FOV. */
class HengstCoreCameraTest {
    @TempDir Path dir;
    FakePlatform platform;
    FakeTime time;
    Clock clock = Clock.fixed(Instant.parse("2026-12-06T10:15:30Z"), ZoneOffset.UTC);
    HengstCore core;

    @BeforeEach void setUp() {
        platform = new FakePlatform(dir);
        platform.inWorld = true;
        platform.worldIdentity = new Object();
        time = new FakeTime();
        core = HengstCore.start(platform, time, clock);
    }

    private void enable(String id) {
        core.activeProfile().module(id).setEnabled(true);
        core.applyConfigForTest();
    }

    @Test void the_catalog_lists_the_m4_features_in_number_order_on_every_version() {
        int last = 0;
        int found = 0;
        for (Feature f : FeatureCatalog.create()) {
            assertTrue(f.number() > last, f.id() + " after " + last);
            last = f.number();
            if (f.number() == 13 || f.number() == 23 || f.number() == 24 || f.number() == 36 || f.number() == 39) {
                found++;
                for (GameVersion v : GameVersion.values()) assertTrue(f.supports(v), f.id() + " on " + v.id());
            }
        }
        assertEquals(5, found);
    }

    @Test void every_m4_feature_is_off_on_first_start() {
        for (String id : new String[] {"reach", "zoom", "freelook", "hitboxes", "static_fov"}) {
            assertFalse(core.activeProfile().module(id).enabled(), id);
        }
        assertEquals(70f, core.zoomTweak().fov(70f));
        assertFalse(core.freelookTweak().decoupled());
        assertEquals(1.1f, core.staticFovTweak().fovModifier(1.1f));
        assertTrue(core.hitboxTweak().shown(0));
    }

    @Test void m4_names_options_keys_and_hints_are_in_both_languages() throws Exception {
        for (String code : new String[] {"en_us", "de_de"}) {
            Set<String> keys = I18nTest.langKeys(code);
            for (String k : new String[] {"hengst.feature.reach", "hengst.feature.zoom", "hengst.option.zoom.factor",
                    "hengst.option.zoom.slow_mouse", "hengst.hint.zoom", "hengst.feature.freelook",
                    "hengst.option.freelook.third_person", "hengst.hint.freelook", "hengst.feature.hitboxes",
                    "hengst.option.hitboxes.colour", "hengst.option.hitboxes.players", "hengst.option.hitboxes.mobs",
                    "hengst.option.hitboxes.others", "hengst.option.hitboxes.eye_height",
                    "hengst.option.hitboxes.look_line", "hengst.choice.hitboxes.game", "hengst.choice.hitboxes.white",
                    "hengst.choice.hitboxes.red", "hengst.feature.static_fov", "hengst.lock.reason",
                    "hengst.lock.own"}) {
                assertTrue(keys.contains(k), code + ": " + k);
            }
        }
    }

    @Test void the_hold_keys_of_zoom_and_freelook_are_registered_on_every_version() {
        for (GameVersion v : GameVersion.values()) {
            boolean zoom = false;
            boolean look = false;
            for (KeySpec k : FeatureCatalog.keys(v)) {
                zoom |= k.id().equals("zoom.hold") && k.mode() == KeySpec.Mode.HOLD;
                look |= k.id().equals("freelook.hold") && k.mode() == KeySpec.Mode.HOLD;
            }
            assertTrue(zoom && look, v.id());
        }
    }

    @Test void the_tweaks_come_from_the_registry() {
        assertSame(core.registry().byId("zoom"), core.zoomTweak());
        assertSame(core.registry().byId("freelook"), core.freelookTweak());
        assertSame(core.registry().byId("hitboxes"), core.hitboxTweak());
        assertSame(core.registry().byId("static_fov"), core.staticFovTweak());
    }

    private int keyIndex(String id) {
        List<KeySpec> keys = core.keySpecs();
        for (int i = 0; i < keys.size(); i++) {
            if (keys.get(i).id().equals(id)) return i;
        }
        throw new AssertionError("no key " + id);
    }

    @Test void the_zoom_key_works_through_the_core_and_a_screen_releases_it() {
        enable("zoom");
        int key = keyIndex("zoom.hold");
        core.onFeatureKey(key, true);
        assertEquals(17.5f, core.zoomTweak().fov(70f), 1e-4f);
        platform.screenOpen = true;
        core.onClientTick();
        assertEquals(70f, core.zoomTweak().fov(70f), "a screen sends the release");
        platform.screenOpen = false;
        core.onFeatureKey(key, false);
    }

    @Test void freelook_starts_from_the_players_view_in_the_core_tick() {
        enable("freelook");
        platform.playerYaw = -45f;
        platform.playerPitch = 20f;
        core.onFeatureKey(keyIndex("freelook.hold"), true);
        core.onClientTick();
        assertTrue(core.freelookTweak().decoupled());
        assertEquals(-45f, core.freelookTweak().yaw());
        assertEquals(20f, core.freelookTweak().pitch());
        core.onFeatureKey(keyIndex("freelook.hold"), false);
        assertFalse(core.freelookTweak().decoupled());
    }

    @Test void reach_shows_the_last_hit_distance_for_three_seconds_and_refuses_nonsense() {
        ReachModule reach = (ReachModule) core.registry().byId("reach");
        core.onReach(3.0);
        core.onClientTick();
        assertEquals("", reach.text(), "off: nothing is taken");
        enable("reach");
        core.onReach(3.14159);
        core.onClientTick();
        assertEquals("Reach: 3.14", reach.text());
        for (double bad : new double[] {Double.NaN, Double.POSITIVE_INFINITY, -0.5, 64.01, 1e300}) {
            core.onReach(bad);
            core.onClientTick();
            assertEquals("Reach: 3.14", reach.text(), "refused: " + bad);
        }
        core.onReach(0.0);
        core.onClientTick();
        assertEquals("Reach: 0.00", reach.text());
        core.onReach(64.0);
        core.onClientTick();
        assertEquals("Reach: 64.00", reach.text());
        time.advanceMillis(3_001);
        core.onClientTick();
        assertEquals("", reach.text(), "gone 3 s after the last hit");
    }

    @Test void the_camera_hooks_allocate_nothing() {
        enable("zoom");
        enable("freelook");
        enable("hitboxes");
        enable("static_fov");
        enable("reach");
        core.onFeatureKey(keyIndex("zoom.hold"), true);
        core.onFeatureKey(keyIndex("freelook.hold"), true);
        core.onClientTick();
        com.sun.management.ThreadMXBean mx =
                (com.sun.management.ThreadMXBean) java.lang.management.ManagementFactory.getThreadMXBean();
        float sink = 0;
        for (int i = 0; i < 20_000; i++) sink += frame(i);
        long before = mx.getThreadAllocatedBytes(Thread.currentThread().getId());
        for (int i = 0; i < 20_000; i++) sink += frame(i);
        long bytes = mx.getThreadAllocatedBytes(Thread.currentThread().getId()) - before;
        assertTrue(bytes < 2048, "allocated " + bytes + " B (" + sink + ")");
    }

    private float frame(int i) {
        float f = core.zoomTweak().fov(70f) + (float) core.zoomTweak().mouseScale();
        core.freelookTweak().turn(0.1, -0.1);
        f += core.freelookTweak().yaw() + core.freelookTweak().pitch();
        f += core.hitboxTweak().boxColor(-1) + (core.hitboxTweak().shown(i % 3) ? 1 : 0);
        f += core.staticFovTweak().fovModifier(1.1f);
        core.onReach(3.0);
        return f;
    }
}
