package io.github.clemensjl.hengst.mod.common;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.restrict.Lockable;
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

/** The M5 world tweaks as the adapters use them. */
class HengstCoreWorldTest {
    private static final String[] IDS = {"fullbright", "block_outline", "item_physics", "particles", "time", "weather",
            "tnt_countdown", "chunk_borders"};

    @TempDir Path dir;
    FakePlatform platform;
    HengstCore core;

    @BeforeEach void setUp() {
        platform = new FakePlatform(dir);
        platform.inWorld = true;
        platform.worldIdentity = new Object();
        core = HengstCore.start(platform, new FakeTime(),
                Clock.fixed(Instant.parse("2026-12-06T10:15:30Z"), ZoneOffset.UTC));
    }

    private void enable(String id) {
        core.activeProfile().module(id).setEnabled(true);
        core.applyConfigForTest();
    }

    private int keyIndex(String id) {
        List<KeySpec> keys = core.keySpecs();
        for (int i = 0; i < keys.size(); i++) {
            if (keys.get(i).id().equals(id)) return i;
        }
        throw new AssertionError("no key " + id);
    }

    @Test void the_catalog_lists_the_m5_features_on_every_version() {
        int found = 0;
        for (Feature f : FeatureCatalog.create()) {
            for (String id : IDS) {
                if (f.id().equals(id)) {
                    found++;
                    for (GameVersion v : GameVersion.values()) assertTrue(f.supports(v), id + " on " + v.id());
                }
            }
        }
        assertEquals(IDS.length, found);
    }

    @Test void no_m5_feature_is_lockable() {
        for (String id : IDS) assertFalse(Lockable.is(id),id + ": spec 9.1 lists no M5 feature");
    }

    @Test void every_m5_feature_is_off_on_first_start_and_answers_the_game() {
        for (String id : IDS) assertFalse(core.activeProfile().module(id).enabled(), id);
        assertEquals(0.2f, core.fullbrightTweak().nightVision(0.2f));
        assertEquals(0x66000000, core.blockOutlineTweak().color(0x66000000));
        assertFalse(core.itemPhysicsTweak().resting());
        assertTrue(core.particlesTweak().keep());
        assertEquals(1234L, core.timeTweak().dayTime(1234L));
        assertEquals(0.5f, core.weatherTweak().rain(0.5f));
        assertFalse(core.tntCountdownTweak().shown());
        assertFalse(core.chunkBordersTweak().takeToggle(false));
    }

    @Test void the_tweaks_come_from_the_registry() {
        assertSame(core.registry().byId("fullbright"), core.fullbrightTweak());
        assertSame(core.registry().byId("block_outline"), core.blockOutlineTweak());
        assertSame(core.registry().byId("item_physics"), core.itemPhysicsTweak());
        assertSame(core.registry().byId("particles"), core.particlesTweak());
        assertSame(core.registry().byId("time"), core.timeTweak());
        assertSame(core.registry().byId("weather"), core.weatherTweak());
        assertSame(core.registry().byId("tnt_countdown"), core.tntCountdownTweak());
        assertSame(core.registry().byId("chunk_borders"), core.chunkBordersTweak());
    }

    @Test void m5_names_options_choices_and_hints_are_in_both_languages() throws Exception {
        for (String code : new String[] {"en_us", "de_de"}) {
            Set<String> keys = I18nTest.langKeys(code);
            for (String id : IDS) assertTrue(keys.contains("hengst.feature." + id), code + ": " + id);
            for (String k : new String[] {"hengst.option.fullbright.strength", "hengst.option.block_outline.colour",
                    "hengst.option.block_outline.opacity", "hengst.choice.block_outline.game",
                    "hengst.choice.block_outline.purple", "hengst.option.particles.amount", "hengst.option.time.hour",
                    "hengst.option.weather.weather", "hengst.choice.weather.clear", "hengst.choice.weather.rain",
                    "hengst.choice.weather.thunder", "hengst.hint.chunk_borders", "hengst.hint.time",
                    "hengst.hint.weather"}) {
                assertTrue(keys.contains(k), code + ": " + k);
            }
        }
    }

    @Test void the_chunk_border_key_comes_through_the_core_once_per_press() {
        enable("chunk_borders");
        int key = keyIndex("chunk_borders.toggle");
        assertEquals(KeySpec.Mode.PRESS, core.keySpecs().get(key).mode());
        core.onFeatureKey(key, true);
        core.onFeatureKey(key, false);
        assertTrue(core.chunkBordersTweak().takeToggle(false));
        assertFalse(core.chunkBordersTweak().takeToggle(false));
    }

    @Test void the_world_hooks_allocate_nothing() {
        for (String id : IDS) enable(id);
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
        float f = core.fullbrightTweak().nightVision(0f) + core.blockOutlineTweak().color(0x66000000);
        f += core.itemPhysicsTweak().spin(1f, 2f) + (core.itemPhysicsTweak().layFlat(false) ? 1 : 0);
        f += core.particlesTweak().keep() ? 1 : 0;
        f += core.timeTweak().dayTime(i) + core.weatherTweak().rain(0.5f) + core.weatherTweak().thunder(0.5f);
        f += core.tntCountdownTweak().label(i % 81).length() + core.tntCountdownTweak().colour(i % 81);
        f += core.chunkBordersTweak().takeToggle(false) ? 1 : 0;
        return f;
    }
}
