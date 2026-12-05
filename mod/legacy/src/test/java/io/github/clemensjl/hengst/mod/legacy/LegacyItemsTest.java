package io.github.clemensjl.hengst.mod.legacy;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import java.lang.management.ManagementFactory;
import java.util.HashMap;
import java.util.Map;
import org.junit.jupiter.api.Test;

/** The parts of the item view that work without a game: no player, slot and icon mapping, the effect snapshot. */
class LegacyItemsTest {
    @Test
    void items_view_reports_none_outside_a_world() {
        LegacyItems items = new LegacyItems(() -> null);
        for (int slot = ItemView.HEAD; slot <= ItemView.FEET; slot++) {
            assertNull(items.armor(slot));
        }
        assertNull(items.armor(-1));
        assertNull(items.armor(4));
        assertNull(items.mainHand());
        assertNull(items.offHand());
        assertEquals(0, items.effectCount());
        assertNull(items.effect(0));
    }

    @Test
    void armor_slots_map_head_to_feet() {
        // PlayerInventory.armor holds the boots at 0 and the helmet at 3.
        assertEquals(3, LegacyItems.armorIndex(ItemView.HEAD));
        assertEquals(2, LegacyItems.armorIndex(ItemView.CHEST));
        assertEquals(1, LegacyItems.armorIndex(ItemView.LEGS));
        assertEquals(0, LegacyItems.armorIndex(ItemView.FEET));
        assertEquals(-1, LegacyItems.armorIndex(-1));
        assertEquals(-1, LegacyItems.armorIndex(4));
    }

    @Test
    void effect_icon_index_maps_to_texture_cell() {
        // textures/gui/container/inventory.png: eight 18 x 18 icons per row from (0, 198), as InventoryScreen draws them.
        assertEquals(0, LegacyCanvas.iconU(0));
        assertEquals(198, LegacyCanvas.iconV(0));
        assertEquals(126, LegacyCanvas.iconU(7));
        assertEquals(198, LegacyCanvas.iconV(7));
        assertEquals(0, LegacyCanvas.iconU(8));
        assertEquals(216, LegacyCanvas.iconV(8));
        assertEquals(90, LegacyCanvas.iconU(13));
        assertEquals(216, LegacyCanvas.iconV(13));
    }

    @Test
    void effect_snapshot_is_reused_when_unchanged() {
        Map<Integer, Object> active = new HashMap<>();
        Object speed = new Object();
        Object vision = new Object();
        active.put(1, speed);
        active.put(16, vision);
        LegacyItems.Snapshot s = new LegacyItems.Snapshot();
        assertEquals(2, s.take(active.values()));
        Object[] array = s.array();
        assertTrue((s.get(0) == speed && s.get(1) == vision) || (s.get(0) == vision && s.get(1) == speed));
        assertEquals(2, s.take(active.values()));
        assertSame(array, s.array(), "the same array is filled again");
        active.remove(1);
        assertEquals(1, s.take(active.values()));
        assertSame(vision, s.get(0));
        assertNull(s.get(1));
        assertNull(array[1], "a handle that left is not kept");
        assertEquals(0, s.take(null));
        assertNull(array[0]);

        active.put(1, speed);
        for (int i = 0; i < 2000; i++) {
            s.take(active.values());                                // warm up
        }
        com.sun.management.ThreadMXBean mx = (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
        long before = mx.getThreadAllocatedBytes(Thread.currentThread().getId());
        for (int i = 0; i < 2000; i++) {
            s.take(active.values());
        }
        long allocated = mx.getThreadAllocatedBytes(Thread.currentThread().getId()) - before;
        // As the other allocation tests of this build (release 8 has no current-thread query): an iterator per
        // snapshot would be over 60 KB.
        assertTrue(allocated < 2048, "allocated " + allocated + " bytes");
    }

    @Test
    void reload_generation_rises_once_per_reload() {
        long g = LegacyPlatform.resourceGeneration();
        LegacyPlatform.onResourcesReloaded();
        assertEquals(g + 1, LegacyPlatform.resourceGeneration());
        assertEquals(g + 1, LegacyPlatform.resourceGeneration(), "reading does not count");
    }
}
