package io.github.clemensjl.hengst.mod.common;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.hud.modules.ComboModule;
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

/** The M3 hooks as the adapters use them: attacks, the forced sprint and sneak keys, the two render tweaks. */
class HengstCoreCombatTest {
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

    private int keyIndex(String id) {
        List<KeySpec> keys = core.keySpecs();
        for (int i = 0; i < keys.size(); i++) {
            if (keys.get(i).id().equals(id)) return i;
        }
        throw new AssertionError("no key " + id);
    }

    private void tap(String id) {
        int i = keyIndex(id);
        core.onFeatureKey(i, true);
        core.onFeatureKey(i, false);
    }

    @Test void the_catalog_lists_the_m3_features_in_number_order() {
        int last = 0;
        int found = 0;
        for (Feature f : FeatureCatalog.create()) {
            assertTrue(f.number() > last, f.id() + " after " + last);
            last = f.number();
            if (f.number() == 12 || f.number() == 14 || f.number() == 22 || f.number() == 27 || f.number() == 30
                    || f.number() == 41) {
                found++;
            }
        }
        assertEquals(6, found);
    }

    @Test void every_m3_feature_is_off_on_first_start() {
        for (String id : new String[] {"combo", "item_counter", "cooldowns", "hit_color", "old_animations", "toggle_sprint"}) {
            assertFalse(core.activeProfile().module(id).enabled(), id);
        }
        assertFalse(core.forceSprintKey());
        assertFalse(core.forceSneakKey());
        assertFalse(core.hitColorTweak().active());
        assertFalse(core.oldAnimationsTweak().active());
    }

    @Test void m3_names_options_and_keys_are_in_both_languages() throws Exception {
        for (String code : new String[] {"en_us", "de_de"}) {
            Set<String> keys = I18nTest.langKeys(code);
            for (String k : new String[] {"hengst.feature.combo", "hengst.option.combo.hide_when_zero",
                    "hengst.feature.item_counter", "hengst.option.item_counter.arrows",
                    "hengst.option.item_counter.potions", "hengst.option.item_counter.totems",
                    "hengst.option.item_counter.hide_zero", "hengst.text.item_counter.arrows",
                    "hengst.text.item_counter.potions", "hengst.text.item_counter.totems", "hengst.feature.cooldowns",
                    "hengst.feature.hit_color", "hengst.option.hit_color.colour", "hengst.option.hit_color.opacity",
                    "hengst.choice.hit_color.red", "hengst.choice.hit_color.orange", "hengst.choice.hit_color.yellow",
                    "hengst.choice.hit_color.lime", "hengst.choice.hit_color.aqua", "hengst.choice.hit_color.blue",
                    "hengst.choice.hit_color.purple", "hengst.choice.hit_color.white", "hengst.feature.old_animations",
                    "hengst.option.old_animations.block_hit", "hengst.feature.toggle_sprint",
                    "hengst.option.toggle_sprint.always_sprint", "hengst.hint.toggle_sprint",
                    "hengst.text.toggle_sprint.sprint_toggled", "hengst.text.toggle_sprint.sprint_always",
                    "hengst.text.toggle_sprint.sneak_toggled"}) {
                assertTrue(keys.contains(k), code + ": " + k);
            }
        }
    }

    @Test void attacks_reach_the_combo_only_while_it_runs() {
        ComboModule combo = (ComboModule) core.registry().byId("combo");
        core.onAttack(5);
        core.onClientTick();
        assertEquals("", combo.text());
        enable("combo");
        core.onAttack(5);
        core.onAttack(5);
        core.onClientTick();
        assertEquals("Combo: 2", combo.text());
    }

    @Test void a_toggled_sprint_holds_the_key_only_in_a_world_without_a_screen() {
        enable("toggle_sprint");
        assertFalse(core.forceSprintKey());
        tap("toggle_sprint.sprint");
        assertTrue(core.forceSprintKey());
        assertFalse(core.forceSneakKey());
        platform.screenOpen = true;
        assertFalse(core.forceSprintKey());
        platform.screenOpen = false;
        platform.inWorld = false;
        assertFalse(core.forceSprintKey());
        platform.inWorld = true;
        tap("toggle_sprint.sneak");
        assertTrue(core.forceSneakKey());
        core.activeProfile().module("toggle_sprint").setEnabled(false);
        core.applyConfigForTest();
        assertFalse(core.forceSprintKey());
        assertFalse(core.forceSneakKey());
    }

    @Test void the_toggle_keys_are_registered_on_every_version() {
        for (GameVersion v : GameVersion.values()) {
            List<KeySpec> keys = FeatureCatalog.keys(v);
            boolean sprint = false;
            boolean sneak = false;
            for (KeySpec k : keys) {
                sprint |= k.id().equals("toggle_sprint.sprint");
                sneak |= k.id().equals("toggle_sprint.sneak");
            }
            assertTrue(sprint && sneak, v.id());
        }
    }

    @Test void the_render_tweaks_come_from_the_registry() {
        assertNotNull(core.hitColorTweak());
        assertSame(core.registry().byId("hit_color"), core.hitColorTweak());
        assertSame(core.registry().byId("old_animations"), core.oldAnimationsTweak());
        platform.version = GameVersion.V1_8_9; // the gate takes the version at the start
        core = HengstCore.start(platform, time, clock);
        enable("old_animations");
        assertTrue(core.oldAnimationsTweak().swingWhileBlocking());
    }

    @Test void the_attack_and_key_hooks_allocate_nothing() {
        enable("combo");
        enable("toggle_sprint");
        com.sun.management.ThreadMXBean mx =
                (com.sun.management.ThreadMXBean) java.lang.management.ManagementFactory.getThreadMXBean();
        boolean any = false;
        for (int i = 0; i < 1000; i++) {
            core.onAttack(5);
            any |= core.forceSprintKey() | core.forceSneakKey();
        }
        long before = mx.getThreadAllocatedBytes(Thread.currentThread().getId());
        for (int i = 0; i < 2000; i++) {
            core.onAttack(5);
            any |= core.forceSprintKey() | core.forceSneakKey();
        }
        long bytes = mx.getThreadAllocatedBytes(Thread.currentThread().getId()) - before;
        assertTrue(bytes < 2048, bytes + " bytes " + any);
    }
}
