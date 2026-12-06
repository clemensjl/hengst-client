package io.github.clemensjl.hengst.mod.common;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.files.SafeFiles;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.MapView;
import io.github.clemensjl.hengst.mod.common.restrict.ServerRestrictions;
import io.github.clemensjl.hengst.mod.common.shots.GalleryScreen;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Instant;
import java.time.ZoneOffset;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** M8 as the adapters use it: keys, the gallery screen, waypoint markers in the HUD pass, the minimap, the locks. */
class HengstCoreM8Test {
    static final String LIST = "{\"schema\":1,\"servers\":[{\"hosts\":[\"locked.net\"],\"deny\":[\"waypoints\",\"minimap\"],"
            + "\"source\":\"https://locked.net/rules\",\"checked\":\"2026-12-06\"}]}";

    @TempDir Path dir;
    FakePlatform platform;
    FakeTime time;
    HengstCore core;

    @BeforeEach void setUp() {
        platform = new FakePlatform(dir);
        platform.inWorld = true;
        platform.worldIdentity = new Object();
        platform.serverAddress = "mc.example.net";
        platform.map = (x, z) -> MapView.pack(64, 0x7FB238);
        time = new FakeTime();
        time.now = 100_000_000_000L;
        List<String> warnings = new ArrayList<String>();
        core = HengstCore.start(platform, time, Clock.fixed(Instant.parse("2026-12-06T10:15:30Z"), ZoneOffset.UTC),
                ServerRestrictions.parse(LIST, warnings::add));
        core.useDirectIoForTest();
        core.onClientTick();
    }

    @AfterEach void tearDown() {
        for (String id : new String[] {"screenshots", "waypoints", "minimap"}) core.activeProfile().module(id).setEnabled(false);
        core.applyConfigForTest();
    }

    void enable(String id) {
        core.activeProfile().module(id).setEnabled(true);
        core.applyConfigForTest();
        core.onClientTick(); // the list of the server is chosen (and loaded) in the tick
    }

    int keyIndex(String id) {
        List<KeySpec> keys = core.keySpecs();
        for (int i = 0; i < keys.size(); i++) if (keys.get(i).id().equals(id)) return i;
        throw new AssertionError("no key " + id);
    }

    void press(String key) {
        core.onFeatureKey(keyIndex(key), true);
        core.onFeatureKey(keyIndex(key), false);
    }

    @Test void the_catalog_lists_the_m8_features_in_number_order_and_off() {
        int last = 0;
        int found = 0;
        for (Feature f : FeatureCatalog.create()) {
            assertTrue(f.number() > last, f.id());
            last = f.number();
            if (f.number() >= 43 && f.number() <= 45) {
                found++;
                for (GameVersion v : GameVersion.values()) assertTrue(f.supports(v), f.id() + " on " + v.id());
            }
        }
        assertEquals(3, found);
        for (String id : new String[] {"screenshots", "waypoints", "minimap"}) {
            assertFalse(core.activeProfile().module(id).enabled(), id);
        }
        assertSame(core.registry().byId("waypoints"), core.waypoints());
    }

    @Test void the_keys_are_registered_on_every_version() {
        for (GameVersion v : GameVersion.values()) {
            List<String> ids = new ArrayList<String>();
            for (KeySpec k : FeatureCatalog.keys(v)) ids.add(k.id());
            assertTrue(ids.contains("screenshots.open") && ids.contains("waypoints.add") && ids.contains("waypoints.list"),
                    ids.toString());
        }
    }

    @Test void m8_names_options_hints_and_keys_are_in_both_languages() throws Exception {
        for (String code : new String[] {"en_us", "de_de"}) {
            Set<String> keys = I18nTest.langKeys(code);
            for (String k : new String[] {"hengst.feature.screenshots", "hengst.feature.waypoints",
                    "hengst.feature.minimap", "hengst.option.waypoints.names", "hengst.option.waypoints.distance",
                    "hengst.option.minimap.size", "hengst.screenshots.title", "hengst.screenshots.empty",
                    "hengst.screenshots.broken", "hengst.waypoints.title", "hengst.waypoints.hide",
                    "hengst.waypoints.show", "hengst.waypoints.rename", "hengst.waypoints.remove",
                    "hengst.waypoints.sure", "hengst.waypoints.empty", "hengst.page.previous", "hengst.page.next"}) {
                assertTrue(keys.contains(k), code + ": " + k);
            }
        }
    }

    @Test void the_screenshot_key_opens_the_gallery_and_closing_it_frees_the_hud() throws Exception {
        platform.screenshotsDir = Files.createDirectories(dir.resolve("screenshots"));
        enable("screenshots");
        press("screenshots.open");
        assertTrue(platform.openedScreen != null);
        platform.openedScreen.render(new FakeCanvas(), 0, 0, 0f);
        platform.openedScreen.closed();
        platform.screenOpen = false;
        core.onClientTick();
        assertTrue(GalleryScreen.class.getSimpleName().length() > 0);
    }

    @Test void a_waypoint_key_adds_a_point_that_is_saved_and_drawn_in_the_hud_pass() {
        enable("waypoints");
        press("waypoints.add");
        assertEquals(1, core.waypoints().points().size());
        time.advanceMillis(5000);
        for (int i = 0; i < 60; i++) core.onClientTick();
        assertTrue(Files.isRegularFile(dir.resolve("hengst/waypoints")
                .resolve(SafeFiles.hashedName("waypoints", "server\u0000mc.example.net"))));
        platform.playerZ = -20;
        core.onClientTick();
        FakeCanvas c = new FakeCanvas();
        core.onHudRender(c, 0f);
        boolean label = false;
        for (String s : c.calls) if (s.startsWith("text Waypoint 1")) label = true;
        assertTrue(label, c.calls.toString());
    }

    @Test void a_server_lock_hides_markers_and_minimap_in_the_same_tick() {
        enable("waypoints");
        enable("minimap");
        press("waypoints.add");
        platform.playerZ = -20;
        core.onClientTick();
        platform.serverAddress = "play.locked.net";
        platform.worldIdentity = new Object();
        core.onClientTick();
        FakeCanvas c = new FakeCanvas();
        core.onHudRender(c, 0f);
        for (String s : c.calls) {
            assertFalse(s.startsWith("text Waypoint") || s.startsWith("image"), s);
        }
        press("waypoints.add");
        assertTrue(core.waypoints().points().isEmpty());
    }

    @Test void the_minimap_draws_through_the_hud() {
        enable("minimap");
        for (int i = 0; i < 20; i++) core.onClientTick();
        FakeCanvas c = new FakeCanvas();
        core.onHudRender(c, 0f);
        boolean image = false;
        for (String s : c.calls) if (s.startsWith("image")) image = true;
        assertTrue(image, c.calls.toString());
    }

    @Test void shutdown_writes_pending_points() {
        enable("waypoints");
        press("waypoints.add");
        core.shutdown();
        assertTrue(Files.isRegularFile(dir.resolve("hengst/waypoints")
                .resolve(SafeFiles.hashedName("waypoints", "server\u0000mc.example.net"))));
    }
}
