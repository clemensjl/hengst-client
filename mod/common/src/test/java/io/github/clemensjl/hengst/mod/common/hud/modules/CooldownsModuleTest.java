package io.github.clemensjl.hengst.mod.common.hud.modules;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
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
import io.github.clemensjl.hengst.mod.common.testutil.FakeItems;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import io.github.clemensjl.hengst.mod.common.testutil.TestContexts;
import java.nio.file.Path;
import java.util.Arrays;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class CooldownsModuleTest {
    @TempDir Path dir;
    FakePlatform platform;
    FakeItems items;
    FakeTime time;
    HudContext ctx;
    ModuleConfig cfg;
    CooldownsModule cooldowns;
    final FakeItems.Stack pearl = new FakeItems.Stack("ender_pearl", 0);
    final FakeItems.Stack shield = new FakeItems.Stack("shield", 336);

    @BeforeEach
    void setUp() {
        platform = new FakePlatform(dir);
        platform.inWorld = true;
        platform.version = GameVersion.V1_21_11;
        items = new FakeItems();
        platform.items = items;
        time = new FakeTime();
        ctx = TestContexts.context(platform, time, new FrameCounter(time), new CpsCounter(time));
        cfg = ModuleConfig.defaults();
        cooldowns = new CooldownsModule();
    }

    private void cooldown(Object stack, int ticks) {
        items.cooldownStacks.add(stack);
        items.cooldownTicks.add(ticks);
    }

    @Test
    void identity_and_default_place() {
        assertEquals("cooldowns", cooldowns.id());
        assertEquals(22, cooldowns.number());
        assertEquals(FeatureGroup.HUD, cooldowns.group());
        assertFalse(cooldowns.supports(GameVersion.V1_8_9), "1.8.9 has no item cooldowns");
        assertTrue(cooldowns.supports(GameVersion.V1_21_11));
        assertTrue(cooldowns.supports(GameVersion.V26_3));
        assertEquals(Anchor.BOTTOM_CENTER, cooldowns.defaultAnchor());
        assertEquals(0, cooldowns.defaultOffsetX());
        assertEquals(-53, cooldowns.defaultOffsetY());
        assertTrue(cooldowns.options().isEmpty());
    }

    @Test
    void each_cooldown_draws_its_item_and_the_seconds_left_rounded_up() {
        cooldown(pearl, 300);
        cooldown(shield, 19);
        cooldowns.tick(ctx, cfg);
        assertEquals(2, cooldowns.entryCount());
        assertEquals("15", cooldowns.entryText(0));
        assertEquals("1", cooldowns.entryText(1));
        FakeCanvas c = new FakeCanvas();
        // per entry: item 16, gap 2, text; 4 between entries; padding 2 on each side
        int w = 2 + 16 + 2 + c.textWidth("15") + 4 + 16 + 2 + c.textWidth("1") + 2;
        assertEquals(w, cooldowns.width(c, cfg));
        assertEquals(16 + 4, cooldowns.height(c, cfg));
        cooldowns.render(c, cfg, ctx);
        int itemCalls = 0;
        for (String call : c.calls) {
            if (call.startsWith("item ")) {
                itemCalls++;
            }
        }
        assertEquals(2, itemCalls);
        assertTrue(c.calls.contains("item ender_pearl 2 2"), c.calls.toString());
        assertTrue(c.calls.contains("item shield " + (2 + 16 + 2 + c.textWidth("15") + 4) + " 2"), c.calls.toString());
    }

    @Test
    void seconds_round_up_and_change_once_per_second() {
        cooldown(pearl, 21);
        cooldowns.tick(ctx, cfg);
        assertEquals("2", cooldowns.entryText(0));
        items.cooldownTicks.set(0, 20);
        cooldowns.tick(ctx, cfg);
        assertEquals("1", cooldowns.entryText(0));
        items.cooldownTicks.set(0, 1);
        cooldowns.tick(ctx, cfg);
        assertEquals("1", cooldowns.entryText(0));
    }

    @Test
    void texts_come_from_a_cache_and_are_not_rebuilt() {
        cooldown(pearl, 300);
        cooldowns.tick(ctx, cfg);
        String first = cooldowns.entryText(0);
        items.cooldownTicks.set(0, 290);
        cooldowns.tick(ctx, cfg);
        assertSame(first, cooldowns.entryText(0));
        items.cooldownTicks.set(0, 20_000 * 20);
        cooldowns.tick(ctx, cfg);
        assertEquals("999+", cooldowns.entryText(0));
    }

    @Test
    void nothing_on_cooldown_or_no_world_has_no_size() {
        FakeCanvas c = new FakeCanvas();
        cooldowns.tick(ctx, cfg);
        assertEquals(0, cooldowns.width(c, cfg));
        assertEquals(0, cooldowns.height(c, cfg));
        cooldown(pearl, 300);
        platform.inWorld = false;
        cooldowns.tick(ctx, cfg);
        assertEquals(0, cooldowns.width(c, cfg));
        cooldowns.render(c, cfg, ctx);
        assertTrue(c.calls.isEmpty());
    }

    @Test
    void at_most_ten_entries() {
        for (int i = 0; i < 12; i++) {
            cooldown(new FakeItems.Stack("item" + i, 0), 40);
        }
        cooldowns.tick(ctx, cfg);
        assertEquals(10, cooldowns.entryCount());
        assertEquals(Arrays.asList("2", "2"), Arrays.asList(cooldowns.entryText(0), cooldowns.entryText(9)));
    }
}
