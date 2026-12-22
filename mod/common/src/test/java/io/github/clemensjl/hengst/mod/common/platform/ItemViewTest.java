package io.github.clemensjl.hengst.mod.common.platform;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.testutil.CountingCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakeItems;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import java.lang.management.ManagementFactory;
import java.nio.file.Paths;
import java.util.Arrays;
import org.junit.jupiter.api.Tag;
import org.junit.jupiter.api.Test;

class ItemViewTest {
    private static final com.sun.management.ThreadMXBean MX =
            (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();

    private static long allocated() {
        return MX.getThreadAllocatedBytes(Thread.currentThread().getId());
    }

    @Tag("interpreted")
    @Test void none_item_view_is_empty_and_allocates_nothing() {
        ItemView none = ItemView.NONE;
        long before = allocated();
        int sum = 0;
        for (int round = 0; round < 1000; round++) {
            for (int slot = ItemView.HEAD; slot <= ItemView.FEET; slot++) {
                if (none.armor(slot) != null) {
                    sum++;
                }
            }
            if (none.mainHand() != null || none.offHand() != null) {
                sum++;
            }
            sum += none.effectCount();
            sum += none.damage(null) + none.maxDamage(null) + none.count(null);
        }
        long bytes = allocated() - before;
        assertEquals(0, sum, "NONE reports nothing");
        assertEquals(0, bytes, "NONE allocated " + bytes + " bytes");
        assertEquals(0, ItemView.HEAD);
        assertEquals(1, ItemView.CHEST);
        assertEquals(2, ItemView.LEGS);
        assertEquals(3, ItemView.FEET);
    }

    @Test void none_is_the_default_of_the_platform_and_the_game_view_has_no_packs() {
        Platform p = new FakePlatform(Paths.get("."));
        Platform plain = new Platform() {
            @Override public GameVersion version() { return GameVersion.V1_8_9; }
            @Override public GameView game() { return p.game(); }
            @Override public InputView input() { return p.input(); }
            @Override public java.nio.file.Path configDir() { return Paths.get("."); }
            @Override public String languageCode() { return "en_us"; }
            @Override public void logWarning(String message) {}
            @Override public void openScreen(UiScreen screen) {}
            @Override public void closeScreen() {}
        };
        assertSame(ItemView.NONE, plain.items());
        GameView bare = new GameView() {
            @Override public boolean inWorld() { return false; }
            @Override public double playerX() { return 0; }
            @Override public double playerY() { return 0; }
            @Override public double playerZ() { return 0; }
            @Override public float playerYaw() { return 0; }
            @Override public boolean hudHidden() { return false; }
            @Override public boolean debugOverlayOpen() { return false; }
            @Override public boolean screenOpen() { return false; }
            @Override public String serverAddress() { return null; }
            @Override public int pingMillis() { return -1; }
            @Override public Object worldIdentity() { return null; }
            @Override public boolean reducedDebugInfo() { return false; }
        };
        assertEquals(0L, bare.resourcePackGeneration());
        assertTrue(bare.resourcePackNames().isEmpty());
    }

    @Test void fake_items_report_damage_and_count() {
        FakeItems items = new FakeItems();
        FakeItems.Stack helmet = new FakeItems.Stack("iron_helmet", 165);
        helmet.damage = 40;
        FakeItems.Stack arrows = new FakeItems.Stack("arrow", 0);
        arrows.count = 37;
        items.armor[ItemView.HEAD] = helmet;
        items.mainHand = arrows;
        items.effects.add(new FakeItems.Effect("Speed", 600, 1));

        assertSame(helmet, items.armor(ItemView.HEAD));
        assertNull(items.armor(ItemView.FEET));
        assertEquals(40, items.damage(helmet));
        assertEquals(165, items.maxDamage(helmet));
        assertEquals(1, items.count(helmet));
        assertEquals(0, items.maxDamage(arrows), "not damageable");
        assertEquals(37, items.count(arrows));
        assertNull(items.offHand());
        assertEquals(1, items.effectCount());
        Object speed = items.effect(0);
        assertEquals(600, items.effectTicksLeft(speed));
        assertEquals(1, items.effectAmplifier(speed));
        assertEquals("Speed", items.effectName(speed));

        FakePlatform platform = new FakePlatform(Paths.get("."));
        assertSame(ItemView.NONE, platform.items(), "a fake platform starts without items");
        platform.items = items;
        assertSame(items, platform.items());
        platform.packs = Arrays.asList("Faithful", "Other");
        platform.packGeneration = 3;
        assertEquals(3L, platform.game().resourcePackGeneration());
        assertEquals(Arrays.asList("Faithful", "Other"), platform.game().resourcePackNames());
    }

    @Test void counting_canvas_records_item_and_icon_calls() {
        assertEquals(16, Canvas.ITEM_SIZE);
        assertEquals(18, Canvas.EFFECT_ICON_SIZE);
        Object stack = new FakeItems.Stack("diamond_boots", 429);
        Object effect = new FakeItems.Effect("Speed", 600, 1);

        CountingCanvas counting = new CountingCanvas();
        counting.item(stack, 1, 2);
        counting.item(stack, 3, 4);
        counting.effectIcon(effect, 5, 6);
        assertEquals(2, counting.items);
        assertEquals(1, counting.effectIcons);

        FakeCanvas logging = new FakeCanvas();
        logging.item(stack, 1, 2);
        logging.effectIcon(effect, 5, 6);
        assertEquals(Arrays.asList("item diamond_boots 1 2", "icon Speed 5 6"), logging.calls);

        Canvas plain = new Canvas() {
            @Override public int width() { return 320; }
            @Override public int height() { return 240; }
            @Override public int fontHeight() { return 9; }
            @Override public int textWidth(String text) { return 0; }
            @Override public void fill(int x1, int y1, int x2, int y2, int argb) {}
            @Override public void text(String text, int x, int y, int argb, boolean shadow) {}
            @Override public void pushTransform(float translateX, float translateY, float scale) {}
            @Override public void popTransform() {}
        };
        plain.item(stack, 0, 0);                            // the defaults draw nothing and do not throw
        plain.effectIcon(effect, 0, 0);
    }
}
