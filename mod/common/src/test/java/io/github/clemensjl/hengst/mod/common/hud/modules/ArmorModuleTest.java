package io.github.clemensjl.hengst.mod.common.hud.modules;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotSame;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.FeatureRegistry;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.hud.CpsCounter;
import io.github.clemensjl.hengst.mod.common.hud.FrameCounter;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.hud.HudRenderer;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import io.github.clemensjl.hengst.mod.common.testutil.CountingCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakeItems;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import io.github.clemensjl.hengst.mod.common.testutil.TestContexts;
import java.lang.management.ManagementFactory;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.stream.Collectors;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Tag;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class ArmorModuleTest {
    private static final int YELLOW = 0xFFFFFF55;
    private static final int RED = 0xFFFF5555;

    @TempDir Path dir;
    FakePlatform platform;
    FakeTime time;
    HudContext ctx;
    FakeItems items;
    ModuleConfig cfg;
    ArmorModule armor;
    FakeItems.Stack helmet;
    FakeItems.Stack boots;

    @BeforeEach
    void setUp() {
        platform = new FakePlatform(dir);
        platform.inWorld = true;
        items = new FakeItems();
        platform.items = items;
        time = new FakeTime();
        ctx = TestContexts.context(platform, time, new FrameCounter(time), new CpsCounter(time));
        cfg = ModuleConfig.defaults();
        armor = new ArmorModule();
        helmet = new FakeItems.Stack("iron_helmet", 165);
        boots = new FakeItems.Stack("diamond_boots", 429);
    }

    private List<String> texts() {
        List<String> t = new ArrayList<>();
        for (int i = 0; i < armor.rowCount(); i++) {
            t.add(armor.rowText(i));
        }
        return t;
    }

    private FakeCanvas draw() {
        FakeCanvas c = new FakeCanvas();
        armor.render(c, cfg, ctx);
        return c;
    }

    private static List<String> only(FakeCanvas c, String prefix) {
        return c.calls.stream().filter(s -> s.startsWith(prefix)).collect(Collectors.toList());
    }

    @Test
    void identity_options_and_default_place() {
        assertEquals("armor", armor.id());
        assertEquals(4, armor.number());
        assertEquals(FeatureGroup.HUD, armor.group());
        for (GameVersion v : GameVersion.values()) {
            assertTrue(armor.supports(v), v.toString());
        }
        assertEquals(Anchor.BOTTOM_RIGHT, armor.defaultAnchor());
        assertEquals(-2, armor.defaultOffsetX());
        assertEquals(-2, armor.defaultOffsetY());
        List<OptionSpec> o = armor.options();
        assertEquals(Arrays.asList("durability", "layout", "color_by_durability", "held_item"),
                o.stream().map(OptionSpec::key).collect(Collectors.toList()));
        assertEquals(Arrays.asList("remaining", "percent", "remaining_max", "none"), Arrays.asList(o.get(0).values()));
        assertEquals("remaining", o.get(0).defaultValue());
        assertEquals(Arrays.asList("vertical", "horizontal"), Arrays.asList(o.get(1).values()));
        assertEquals("vertical", o.get(1).defaultValue());
        assertEquals(Boolean.TRUE, o.get(2).defaultValue());
        assertEquals(Boolean.FALSE, o.get(3).defaultValue());
    }

    @Test
    void rows_follow_slot_order_and_skip_empty_slots() {
        FakeItems.Stack legs = new FakeItems.Stack("chain_leggings", 225);
        items.armor[ItemView.FEET] = boots;
        items.armor[ItemView.LEGS] = legs;
        items.armor[ItemView.HEAD] = helmet;
        armor.tick(ctx, cfg);
        assertEquals(3, armor.rowCount());
        assertSame(helmet, armor.rowStack(0));
        assertSame(legs, armor.rowStack(1));
        assertSame(boots, armor.rowStack(2));
        assertEquals(Arrays.asList("165", "225", "429"), texts());

        FakeCanvas c = draw();
        assertEquals(Arrays.asList("item iron_helmet 2 2", "item chain_leggings 2 18", "item diamond_boots 2 34"),
                only(c, "item "));
        // text right of the item, vertically centred in the 16 px row
        assertTrue(c.calls.contains("text 165 20 5 ffffffff true"), c.calls.toString());
        assertEquals(2 + 3 * 16 + 2, armor.height(c, cfg));
        assertEquals(2 + 16 + 2 + 18 + 2, armor.width(c, cfg), "widest row: item, gap, three digits");
    }

    @Test
    void horizontal_layout_puts_rows_side_by_side() {
        items.armor[ItemView.HEAD] = helmet;
        items.armor[ItemView.FEET] = boots;
        cfg.setOption("layout", "horizontal");
        armor.tick(ctx, cfg);
        FakeCanvas c = draw();
        // row 1 at 2, width 16 + 2 + 18 = 36, then a 4 px gap
        assertEquals(Arrays.asList("item iron_helmet 2 2", "item diamond_boots 42 2"), only(c, "item "));
        assertEquals(2 + 36 + 4 + 36 + 2, armor.width(c, cfg));
        assertEquals(2 + 16 + 2, armor.height(c, cfg));
    }

    @Test
    void durability_styles_render_as_specified() {
        helmet.damage = 100;                               // 65 of 165 left
        items.armor[ItemView.HEAD] = helmet;
        items.armor[ItemView.FEET] = boots;
        armor.tick(ctx, cfg);
        assertEquals(Arrays.asList("65", "429"), texts());
        cfg.setOption("durability", "percent");
        armor.tick(ctx, cfg);
        assertEquals(Arrays.asList("39%", "100%"), texts(), "rounded down");
        cfg.setOption("durability", "remaining_max");
        armor.tick(ctx, cfg);
        assertEquals(Arrays.asList("65/165", "429/429"), texts());
        cfg.setOption("durability", "none");
        armor.tick(ctx, cfg);
        assertEquals(Arrays.asList("", ""), texts());
        FakeCanvas c = draw();
        assertTrue(only(c, "text ").isEmpty());
        assertEquals(2 + 16 + 2, armor.width(c, cfg), "only the items");
    }

    @Test
    void non_damageable_item_shows_count_only_above_one() {
        cfg.setOption("held_item", true);
        FakeItems.Stack pumpkin = new FakeItems.Stack("carved_pumpkin", 0);
        FakeItems.Stack arrows = new FakeItems.Stack("arrow", 0);
        arrows.count = 37;
        items.armor[ItemView.HEAD] = pumpkin;
        items.mainHand = arrows;
        armor.tick(ctx, cfg);
        assertEquals(Arrays.asList("", "37"), texts());
        cfg.setOption("durability", "percent");
        armor.tick(ctx, cfg);
        assertEquals(Arrays.asList("", "37"), texts(), "the style is about durability only");
        arrows.count = 1;
        armor.tick(ctx, cfg);
        assertEquals(Arrays.asList("", ""), texts());
    }

    @Test
    void held_item_row_only_with_option() {
        FakeItems.Stack sword = new FakeItems.Stack("diamond_sword", 1561);
        items.mainHand = sword;
        items.offHand = new FakeItems.Stack("shield", 336);
        items.armor[ItemView.CHEST] = new FakeItems.Stack("iron_chestplate", 240);
        armor.tick(ctx, cfg);
        assertEquals(Arrays.asList("240"), texts(), "off by default; the off hand is never shown");
        cfg.setOption("held_item", true);
        armor.tick(ctx, cfg);
        assertEquals(Arrays.asList("240", "1561"), texts());
        assertSame(sword, armor.rowStack(1), "the main hand comes after the feet");
        items.armor[ItemView.CHEST] = null;
        armor.tick(ctx, cfg);
        assertEquals(Arrays.asList("1561"), texts());
    }

    @Test
    void nothing_equipped_has_no_size() {
        armor.tick(ctx, cfg);
        FakeCanvas c = draw();
        assertEquals(0, armor.width(c, cfg));
        assertEquals(0, armor.height(c, cfg));
        assertTrue(c.calls.isEmpty());
        items.armor[ItemView.HEAD] = helmet;
        armor.tick(ctx, cfg);
        assertTrue(armor.width(c, cfg) > 0);
        platform.inWorld = false;                          // outside a world nothing is read
        armor.tick(ctx, cfg);
        assertEquals(0, armor.rowCount());
        assertEquals(0, armor.height(c, cfg));
    }

    @Test
    void colour_thresholds_at_50_and_25_percent() {
        FakeItems.Stack s = new FakeItems.Stack("test_boots", 100);
        items.armor[ItemView.FEET] = s;
        int[][] cases = {{0, 0xFFFFFFFF}, {50, 0xFFFFFFFF}, {51, YELLOW}, {75, YELLOW}, {76, RED}, {99, RED}};
        for (int[] k : cases) {
            s.damage = k[0];
            armor.tick(ctx, cfg);
            List<String> t = only(draw(), "text ");
            assertEquals(1, t.size());
            assertTrue(t.get(0).contains(String.format("%08x", k[1])), "damage " + k[0] + ": " + t);
        }
        cfg.setTextColor(0xFF55FFFF);
        s.damage = 50;
        armor.tick(ctx, cfg);
        assertTrue(only(draw(), "text ").get(0).contains("ff55ffff"), "above half: the module colour");
        cfg.setOption("color_by_durability", false);
        s.damage = 99;
        armor.tick(ctx, cfg);
        assertTrue(only(draw(), "text ").get(0).contains("ff55ffff"), "colouring off: the number stays the carrier");
    }

    @Test
    void text_is_rebuilt_only_on_change() {
        items.armor[ItemView.HEAD] = helmet;
        items.armor[ItemView.FEET] = boots;
        armor.tick(ctx, cfg);
        String head = armor.rowText(0);
        String feet = armor.rowText(1);
        for (int i = 0; i < 100; i++) {
            armor.tick(ctx, cfg);
        }
        assertSame(head, armor.rowText(0));
        assertSame(feet, armor.rowText(1));
        helmet.damage = 1;
        armor.tick(ctx, cfg);
        assertEquals("164", armor.rowText(0));
        assertSame(feet, armor.rowText(1), "only the changed slot is rebuilt");
        FakeItems.Stack other = new FakeItems.Stack("iron_helmet", 165);
        other.damage = 1;
        String before = armor.rowText(0);
        items.armor[ItemView.HEAD] = other;                // another stack with the same numbers
        armor.tick(ctx, cfg);
        assertSame(other, armor.rowStack(0));
        assertEquals("164", armor.rowText(0));
        assertNotSame(null, before);
    }

    // ---- allocation, exact under -Xint ----

    private static final com.sun.management.ThreadMXBean MX =
            (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();

    private static long allocated() {
        return MX.getThreadAllocatedBytes(Thread.currentThread().getId());
    }

    /**
     * One change builds one String: "164/165" has 7 Latin-1 chars, a 24-byte String plus a byte[7] of 24 bytes =
     * 48; with 16 bytes of slack a second String (at least 48 bytes) breaks the bound.
     */
    private static final long ONE_STRING = 24 + ((16 + 7 + 7) & ~7) + 16;

    private HudRenderer renderer() {
        FeatureRegistry reg = new FeatureRegistry();
        reg.register(armor);
        Profile p = new Profile();
        ModuleConfig c = p.module("armor");
        c.setEnabled(true);
        c.setAnchor(Anchor.BOTTOM_RIGHT);
        c.setOption("durability", "remaining_max");
        c.setOption("held_item", true);
        HudRenderer r = TestContexts.renderer(reg, GameVersion.V1_21_11);
        r.rebuild(p);
        return r;
    }

    @Tag("interpreted")
    @Test
    void text_change_allocates_one_string_and_nothing_else() {
        items.armor[ItemView.HEAD] = helmet;
        items.armor[ItemView.FEET] = boots;
        items.mainHand = new FakeItems.Stack("diamond_sword", 1561);
        HudRenderer r = renderer();
        CountingCanvas canvas = new CountingCanvas();
        for (int i = 0; i < 3000; i++) {
            r.tick(ctx);
            r.render(canvas, ctx);
        }
        long maxChange = 0;
        long quiet = 0;
        int changes = 0;
        for (int i = 0; i < 20000; i++) {
            if (i % 20 == 19) {
                helmet.damage = 1 + (i / 20) % 9;          // "156/165" to "164/165": always 7 chars
            }
            long before = allocated();
            r.tick(ctx);
            long used = allocated() - before;
            if (i % 20 == 19) {
                changes++;
                maxChange = Math.max(maxChange, used);
            } else {
                quiet += used;
            }
        }
        assertTrue(changes >= 900);
        assertEquals(0, quiet, "ticks without a change allocated " + quiet + " bytes");
        assertTrue(maxChange <= ONE_STRING, "a change allocated " + maxChange + " bytes, bound " + ONE_STRING);
    }

    @Tag("interpreted")
    @Test
    void frame_and_tick_allocate_nothing_in_steady_state() {
        helmet.damage = 100;
        items.armor[ItemView.HEAD] = helmet;
        items.armor[ItemView.CHEST] = new FakeItems.Stack("iron_chestplate", 240);
        items.armor[ItemView.FEET] = boots;
        FakeItems.Stack arrows = new FakeItems.Stack("arrow", 0);
        arrows.count = 12;
        items.mainHand = arrows;
        HudRenderer r = renderer();
        CountingCanvas canvas = new CountingCanvas();
        for (int i = 0; i < 3000; i++) {
            r.tick(ctx);
            r.render(canvas, ctx);
        }
        int itemsBefore = canvas.items;
        long frameBytes = 0;
        long tickBytes = 0;
        for (int i = 0; i < 20000; i++) {
            long before = allocated();
            r.tick(ctx);
            tickBytes += allocated() - before;
            before = allocated();
            r.render(canvas, ctx);
            frameBytes += allocated() - before;
        }
        assertEquals(4 * 20000, canvas.items - itemsBefore, "four rows drawn every frame");
        assertEquals(0, frameBytes, "frames allocated " + frameBytes + " bytes");
        assertEquals(0, tickBytes, "ticks allocated " + tickBytes + " bytes");
    }
}
