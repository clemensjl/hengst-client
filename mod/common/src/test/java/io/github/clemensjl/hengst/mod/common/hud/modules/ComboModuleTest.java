package io.github.clemensjl.hengst.mod.common.hud.modules;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.hud.CpsCounter;
import io.github.clemensjl.hengst.mod.common.hud.FrameCounter;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import io.github.clemensjl.hengst.mod.common.testutil.TestContexts;
import java.nio.file.Path;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class ComboModuleTest {
    @TempDir Path dir;
    FakePlatform platform;
    FakeTime time;
    HudContext ctx;
    ModuleConfig cfg;
    ComboModule combo;

    @BeforeEach
    void setUp() {
        platform = new FakePlatform(dir);
        platform.inWorld = true;
        platform.worldIdentity = new Object();
        time = new FakeTime();
        ctx = TestContexts.context(platform, time, new FrameCounter(time), new CpsCounter(time));
        cfg = ModuleConfig.defaults();
        combo = new ComboModule();
    }

    private void hit(int target) {
        combo.onAttack(target, time.now);
    }

    private String tick() {
        combo.tick(ctx, cfg);
        return combo.text();
    }

    @Test
    void identity_options_and_default_place() {
        assertEquals("combo", combo.id());
        assertEquals(12, combo.number());
        assertEquals(FeatureGroup.HUD, combo.group());
        for (GameVersion v : GameVersion.values()) {
            assertTrue(combo.supports(v), v.toString());
        }
        assertEquals(Anchor.TOP_RIGHT, combo.defaultAnchor());
        assertEquals(-2, combo.defaultOffsetX());
        assertEquals(122, combo.defaultOffsetY());
        assertEquals(1, combo.options().size());
        assertEquals("hide_when_zero", combo.options().get(0).key());
        assertEquals(Boolean.TRUE, combo.options().get(0).defaultValue());
    }

    @Test
    void hits_on_one_target_count_up() {
        assertEquals("", tick());
        hit(7);
        assertEquals("Combo: 1", tick());
        time.advanceMillis(500);
        hit(7);
        time.advanceMillis(500);
        hit(7);
        assertEquals("Combo: 3", tick());
    }

    @Test
    void another_target_starts_again_at_one() {
        hit(7);
        hit(7);
        hit(8);
        assertEquals("Combo: 1", tick());
        hit(8);
        assertEquals("Combo: 2", tick());
    }

    @Test
    void three_seconds_between_hits_continue_and_more_restart() {
        hit(7);
        time.advanceMillis(3000);
        hit(7);
        assertEquals("Combo: 2", tick());
        time.advanceMillis(3001);
        hit(7);
        assertEquals("Combo: 1", tick());
    }

    @Test
    void the_combo_ends_three_seconds_after_the_last_hit() {
        hit(7);
        hit(7);
        time.advanceMillis(3000);
        assertEquals("Combo: 2", tick());
        time.advanceMillis(1);
        assertEquals("", tick());
        cfg.setOption("hide_when_zero", false);
        assertEquals("Combo: 0", tick());
    }

    @Test
    void own_damage_ends_the_combo_and_the_next_hit_starts_at_one() {
        hit(7);
        hit(7);
        assertEquals("Combo: 2", tick());
        platform.playerHurtTime = 10;
        assertEquals("", tick());
        platform.playerHurtTime = 9; // the same hurt counting down is no new damage
        hit(7);
        assertEquals("Combo: 1", tick());
        platform.playerHurtTime = 8;
        hit(7);
        assertEquals("Combo: 2", tick());
        platform.playerHurtTime = 10; // new damage while the animation still ran
        assertEquals("", tick());
    }

    @Test
    void a_new_world_ends_the_combo() {
        hit(7);
        hit(7);
        assertEquals("Combo: 2", tick());
        platform.worldIdentity = new Object();
        assertEquals("", tick());
    }

    @Test
    void outside_a_world_nothing_is_shown() {
        hit(7);
        platform.inWorld = false;
        platform.worldIdentity = null;
        assertEquals("", tick());
        FakeCanvas c = new FakeCanvas();
        assertEquals(0, combo.width(c, cfg));
    }

    @Test
    void switching_off_ends_the_combo() {
        hit(7);
        hit(7);
        tick();
        ModuleConfig off = ModuleConfig.defaults();
        off.setEnabled(false);
        combo.onConfigChanged(off);
        hit(7);
        assertEquals("Combo: 1", tick());
    }

    @Test
    void text_is_rebuilt_only_on_change() {
        hit(7);
        String first = tick();
        for (int i = 0; i < 20; i++) {
            time.advanceMillis(50);
            assertSame(first, tick());
        }
    }
}
