package io.github.clemensjl.hengst.mod.modern;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;

import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import java.lang.management.ManagementFactory;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;

/** The parts of the item view that work without a game: no player, the effect snapshot, the reload counter. */
class ModernItemsTest {
    @Test
    void items_view_reports_none_outside_a_world() {
        ModernItems items = new ModernItems(() -> null);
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
    void effect_snapshot_is_reused_when_unchanged() {
        // The game keeps its effects in a HashMap and hands out values(): the same kind of collection here.
        Map<Integer, Object> active = new HashMap<>();
        Object speed = new Object();
        Object vision = new Object();
        active.put(1, speed);
        active.put(16, vision);
        ModernItems.Snapshot s = new ModernItems.Snapshot();
        assertEquals(2, s.take(active.values()));
        Object[] array = s.array();
        List<Object> seen = new ArrayList<>();
        seen.add(s.get(0));
        seen.add(s.get(1));
        assertEquals(2, seen.size());
        assertEquals(true, seen.contains(speed) && seen.contains(vision));
        assertNull(s.get(2));
        assertNull(s.get(-1));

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
        long before = mx.getCurrentThreadAllocatedBytes();
        for (int i = 0; i < 2000; i++) {
            s.take(active.values());
        }
        long allocated = mx.getCurrentThreadAllocatedBytes() - before;
        assertEquals(0, allocated, "allocated " + allocated + " bytes");
    }

    @Test
    void effect_snapshot_grows_for_many_effects() {
        Map<Integer, Object> active = new HashMap<>();
        for (int i = 0; i < 40; i++) {
            active.put(i, new Object());
        }
        ModernItems.Snapshot s = new ModernItems.Snapshot();
        assertEquals(40, s.take(active.values()));
        for (int i = 0; i < 40; i++) {
            assertSame(active.get(i), s.get(i), "HashMap of small integer keys iterates in key order");
        }
    }

    @Test
    void reload_generation_rises_only_when_the_game_replaces_its_pack_list() {
        ModernPlatform.Generation g = new ModernPlatform.Generation();
        List<Object> first = Collections.emptyList();
        long a = g.update(first);
        assertEquals(a, g.update(first), "same list, no reload");
        List<Object> second = new ArrayList<>();
        long b = g.update(second);
        assertEquals(a + 1, b);
        assertEquals(b, g.update(second));
        assertEquals(b + 1, g.update(null), "no repository yet counts as a change once");
        assertEquals(b + 1, g.update(null));
    }
}
