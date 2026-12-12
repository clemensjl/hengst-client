package io.github.clemensjl.hengst.mod.common.hud.modules;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.I18n;
import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.hud.CpsCounter;
import io.github.clemensjl.hengst.mod.common.hud.FrameCounter;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import io.github.clemensjl.hengst.mod.common.testutil.FakeItems;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import io.github.clemensjl.hengst.mod.common.testutil.TestContexts;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class ItemCounterModuleTest {
    @TempDir Path dir;
    FakePlatform platform;
    FakeItems items;
    FakeTime time;
    HudContext ctx;
    ModuleConfig cfg;
    ItemCounterModule counter;

    @BeforeEach
    void setUp() {
        platform = new FakePlatform(dir);
        platform.inWorld = true;
        platform.version = GameVersion.V26_3;
        items = new FakeItems();
        platform.items = items;
        time = new FakeTime();
        ctx = TestContexts.context(platform, time, new FrameCounter(time), new CpsCounter(time));
        ctx.setI18n(I18n.load("en_us"));
        cfg = ModuleConfig.defaults();
        counter = new ItemCounterModule();
    }

    private void counts(int arrows, int potions, int totems) {
        items.inventory[ItemView.ARROWS] = arrows;
        items.inventory[ItemView.POTIONS] = potions;
        items.inventory[ItemView.TOTEMS] = totems;
    }

    private String tick() {
        counter.tick(ctx, cfg);
        return counter.text();
    }

    private static List<String> keys(List<OptionSpec> specs) {
        List<String> out = new ArrayList<String>();
        for (OptionSpec s : specs) {
            out.add(s.key());
        }
        return out;
    }

    @Test
    void identity_options_and_default_place() {
        assertEquals("item_counter", counter.id());
        assertEquals(14, counter.number());
        assertEquals(FeatureGroup.HUD, counter.group());
        for (GameVersion v : GameVersion.values()) {
            assertTrue(counter.supports(v), v.toString());
        }
        assertEquals(Anchor.TOP_RIGHT, counter.defaultAnchor());
        assertEquals(-2, counter.defaultOffsetX());
        assertEquals(136, counter.defaultOffsetY());
        assertEquals(java.util.Arrays.asList("arrows", "potions", "totems", "hide_zero"), keys(counter.options()));
        for (OptionSpec o : counter.options()) {
            assertEquals(Boolean.TRUE, o.defaultValue(), o.key());
        }
        assertEquals(java.util.Arrays.asList("arrows", "potions", "hide_zero"),
                keys(counter.options(GameVersion.V1_8_9)));
        assertEquals(keys(counter.options()), keys(counter.options(GameVersion.V1_21_11)));
    }

    @Test
    void counts_are_shown_with_their_labels() {
        counts(64, 3, 1);
        assertEquals("Arrows: 64  Potions: 3  Totems: 1", tick());
    }

    @Test
    void totems_are_never_shown_on_1_8_9() {
        platform.version = GameVersion.V1_8_9;
        counts(12, 2, 5);
        assertEquals("Arrows: 12  Potions: 2", tick());
    }

    @Test
    void kinds_with_zero_are_hidden_unless_the_option_is_off() {
        counts(0, 3, 0);
        assertEquals("Potions: 3", tick());
        cfg.setOption("hide_zero", false);
        time.advanceMillis(0);
        counter.onConfigChanged(cfg);
        assertEquals("Arrows: 0  Potions: 3  Totems: 0", tick());
    }

    @Test
    void nothing_to_show_has_no_size() {
        counts(0, 0, 0);
        assertEquals("", tick());
        assertEquals(0, counter.width(new io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas(), cfg));
        platform.inWorld = false;
        counts(5, 5, 5);
        counter.onConfigChanged(cfg);
        assertEquals("", tick());
    }

    @Test
    void kinds_switched_off_are_left_out() {
        counts(64, 3, 1);
        cfg.setOption("arrows", false);
        cfg.setOption("totems", false);
        assertEquals("Potions: 3", tick());
    }

    @Test
    void the_inventory_is_read_every_10_ticks_and_the_text_built_only_on_change() {
        counts(64, 3, 1);
        String first = tick();
        assertEquals(3, items.inventoryCalls);
        counts(63, 3, 1);
        for (int i = 0; i < 9; i++) {
            assertSame(first, tick());
        }
        assertEquals(3, items.inventoryCalls);
        assertEquals("Arrows: 63  Potions: 3  Totems: 1", tick());
        assertEquals(6, items.inventoryCalls);
        String second = counter.text();
        for (int i = 0; i < 30; i++) {
            assertSame(second, tick());
        }
    }

    @Test
    void the_labels_follow_the_language() {
        counts(64, 3, 1);
        assertEquals("Arrows: 64  Potions: 3  Totems: 1", tick());
        ctx.setI18n(I18n.load("de_de"));
        assertEquals("Pfeile: 64  Tränke: 3  Totems: 1", tick());
        assertFalse(counter.text().isEmpty());
    }
}
