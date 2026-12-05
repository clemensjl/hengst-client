package io.github.clemensjl.hengst.mod.common;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.RestrictionPolicy;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import java.util.Arrays;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Instant;
import java.time.ZoneOffset;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** The vanilla tweaks (M2) as the core runs them: off on first start, applied with every pass, switched off by a lock. */
class HengstCoreTweaksTest {
    @TempDir Path dir;
    FakePlatform platform;
    FakeTime time;
    Clock clock = Clock.fixed(Instant.parse("2026-12-05T10:15:30Z"), ZoneOffset.UTC);

    @BeforeEach void setUp() {
        platform = new FakePlatform(dir);
        time = new FakeTime();
    }

    static List<VanillaTweak> tweaks() {
        List<VanillaTweak> out = new ArrayList<VanillaTweak>();
        for (Feature f : FeatureCatalog.create()) {
            if (f instanceof VanillaTweak) out.add((VanillaTweak) f);
        }
        return out;
    }

    @Test void every_tweak_is_off_on_first_start_so_the_default_selection_stays_the_four_m0_modules() {
        for (GameVersion v : GameVersion.values()) {
            platform.version = v;
            HengstCore core = HengstCore.start(platform, time, clock);
            assertFalse(tweaks().isEmpty());
            for (VanillaTweak t : tweaks()) {
                assertFalse(core.activeProfile().module(t.id()).enabled(), t.id() + " on " + v.id());
                assertFalse(FeatureState.on(t.number()), t.id() + " on " + v.id());
            }
        }
    }

    @Test void every_tweak_has_its_name_and_option_labels_in_both_languages() throws Exception {
        for (String code : new String[] {"en_us", "de_de"}) {
            Set<String> keys = I18nTest.langKeys(code);
            for (VanillaTweak t : tweaks()) {
                assertTrue(keys.contains("hengst.feature." + t.id()), code + ": name of " + t.id());
                for (OptionSpec o : t.options()) {
                    assertTrue(keys.contains("hengst.option." + t.id() + "." + o.key()), code + ": " + t.id() + "." + o.key());
                    if (o.kind() == OptionSpec.Kind.CHOICE) {
                        for (String value : o.values()) {
                            assertTrue(keys.contains("hengst.choice." + t.id() + "." + value), code + ": " + t.id() + " " + value);
                        }
                    }
                }
            }
        }
    }

    @Test void a_server_lock_switches_an_enabled_tweak_off_through_the_normal_pass() {
        RestrictionPolicy lockOnServer = new RestrictionPolicy() {
            @Override public boolean restricted(Feature feature, String server) {
                return "mc.example.net".equals(server);
            }
        };
        HengstCore core = HengstCore.start(platform, time, clock, lockOnServer);
        core.activeProfile().module("scoreboard").setEnabled(true);
        core.activeProfile().module("scoreboard").setOption("scale", 0.5);
        core.activeProfile().module("boss_bar").setEnabled(true);
        core.activeProfile().module("boss_bar").setOption("hidden", true);
        core.applyConfigForTest();
        assertTrue(core.scoreboardTweak().active());
        assertEquals(0.5f, core.scoreboardTweak().scale());
        assertTrue(core.bossBarTweak().hidden());

        platform.serverAddress = "mc.example.net";
        core.onClientTick();
        assertFalse(core.scoreboardTweak().active());
        assertEquals(1.0f, core.scoreboardTweak().scale());
        assertFalse(core.bossBarTweak().hidden());

        platform.serverAddress = null;
        core.onClientTick();
        assertEquals(0.5f, core.scoreboardTweak().scale());
        assertTrue(core.bossBarTweak().hidden());
    }

    @Test void saturation_is_ticked_and_drawn_by_the_core_only_while_on_and_not_locked() {
        RestrictionPolicy lockOnServer = new RestrictionPolicy() {
            @Override public boolean restricted(Feature feature, String server) {
                return "mc.example.net".equals(server);
            }
        };
        HengstCore core = HengstCore.start(platform, time, clock, lockOnServer);
        platform.inWorld = true;
        platform.foodLevel = 20;
        platform.saturation = 3.2f;
        FakeCanvas canvas = new FakeCanvas();
        core.onClientTick();
        core.onSaturationRender(canvas);
        assertTrue(canvas.calls.isEmpty(), "off by default");

        core.activeProfile().module("saturation").setEnabled(true);
        core.applyConfigForTest();
        core.onClientTick();
        core.onSaturationRender(canvas);
        assertEquals(Arrays.asList("text 3.2 253 202 ffffaa00 true"), canvas.calls);

        platform.serverAddress = "mc.example.net";
        core.onClientTick();
        canvas.calls.clear();
        core.onSaturationRender(canvas);
        assertTrue(canvas.calls.isEmpty(), "locked");
    }

    @Test void a_throwing_game_view_in_the_saturation_render_is_logged_once_and_never_leaves_the_hook() {
        HengstCore core = HengstCore.start(platform, time, clock);
        core.activeProfile().module("saturation").setEnabled(true);
        core.applyConfigForTest();
        platform.inWorld = true;
        platform.foodLevel = 20;
        platform.foodLevelFailure = new IllegalStateException("boom");
        FakeCanvas canvas = new FakeCanvas();
        core.onSaturationRender(canvas);
        core.onSaturationRender(canvas);
        core.onClientTick();
        long logged = platform.warnings.stream().filter(w -> w.contains("IllegalStateException")).count();
        assertTrue(logged >= 1 && logged <= 2, platform.warnings.toString());   // render and tick are separate sites
    }

    @Test void the_crosshair_hook_tells_the_adapter_whether_the_game_draws_its_own() {
        RestrictionPolicy lockOnServer = new RestrictionPolicy() {
            @Override public boolean restricted(Feature feature, String server) {
                return "mc.example.net".equals(server);
            }
        };
        HengstCore core = HengstCore.start(platform, time, clock, lockOnServer);
        platform.inWorld = true;
        FakeCanvas canvas = new FakeCanvas();
        assertFalse(core.onCrosshairRender(canvas), "off: the game draws its crosshair");
        assertTrue(canvas.calls.isEmpty());

        core.activeProfile().module("crosshair").setEnabled(true);
        core.applyConfigForTest();
        assertTrue(core.onCrosshairRender(canvas));
        assertEquals(8, canvas.calls.size());                        // the default cross with its outline

        canvas.calls.clear();
        platform.screenOpen = true;
        assertTrue(core.onCrosshairRender(canvas), "on: the game's crosshair stays hidden even when ours is");
        assertTrue(canvas.calls.isEmpty());
        platform.screenOpen = false;

        platform.serverAddress = "mc.example.net";
        core.onClientTick();
        assertFalse(core.onCrosshairRender(canvas), "locked: back to the game's crosshair");
        assertTrue(canvas.calls.isEmpty());
    }

    @Test void a_failing_crosshair_falls_back_to_the_game_and_is_logged_once() {
        HengstCore core = HengstCore.start(platform, time, clock);
        core.activeProfile().module("crosshair").setEnabled(true);
        core.applyConfigForTest();
        platform.inWorld = true;
        platform.screenOpenFailure = new IllegalStateException("boom");
        FakeCanvas canvas = new FakeCanvas();
        assertFalse(core.onCrosshairRender(canvas));
        assertFalse(core.onCrosshairRender(canvas));
        assertEquals(1, platform.warnings.stream().filter(w -> w.contains("crosshair")).count(), platform.warnings.toString());
    }

    @Test void the_tab_ping_tweak_is_the_registered_one() {
        HengstCore core = HengstCore.start(platform, time, clock);
        assertTrue(core.tabPingTweak() == core.registry().byId("tab_ping"));
        assertFalse(core.tabPingTweak().active());
    }

    @Test void the_overlays_tweak_follows_the_profile_and_the_lock() {
        RestrictionPolicy lockOnServer = new RestrictionPolicy() {
            @Override public boolean restricted(Feature feature, String server) {
                return "mc.example.net".equals(server);
            }
        };
        HengstCore core = HengstCore.start(platform, time, clock, lockOnServer);
        assertTrue(core.overlaysTweak() == core.registry().byId("overlays"));
        assertFalse(core.overlaysTweak().hidesPumpkin());
        core.activeProfile().module("overlays").setEnabled(true);
        core.applyConfigForTest();
        assertTrue(core.overlaysTweak().hidesPumpkin());
        assertEquals(0.3f, core.overlaysTweak().fireOffset());
        platform.serverAddress = "mc.example.net";
        core.onClientTick();
        assertFalse(core.overlaysTweak().hidesPumpkin());
        assertEquals(0f, core.overlaysTweak().fireOffset());
    }
}
