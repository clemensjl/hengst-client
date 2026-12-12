package io.github.clemensjl.hengst.mod.common.hud.modules;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.I18n;
import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureRegistry;
import io.github.clemensjl.hengst.mod.common.hud.CpsCounter;
import io.github.clemensjl.hengst.mod.common.hud.FrameCounter;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.hud.HudRenderer;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import io.github.clemensjl.hengst.mod.common.testutil.CountingCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakeItems;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import io.github.clemensjl.hengst.mod.common.testutil.TestContexts;
import java.lang.management.ManagementFactory;
import java.nio.file.Path;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Tag;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** Combo, item counter, cooldowns and toggle sprint through the real renderer: 0 bytes while nothing shown changes. */
@Tag("interpreted")
class CombatModulesAllocationTest {
    private static final com.sun.management.ThreadMXBean MX =
            (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();

    @TempDir Path dir;
    FakePlatform platform;
    FakeItems items;
    FakeTime time;
    HudContext ctx;
    ComboModule combo;
    ToggleSprintModule toggle;
    ReachModule reach;
    HudRenderer renderer;
    CountingCanvas canvas;

    @BeforeEach
    void setUp() {
        platform = new FakePlatform(dir);
        platform.version = GameVersion.V26_3;
        platform.inWorld = true;
        platform.worldIdentity = new Object();
        items = new FakeItems();
        items.inventory[ItemView.ARROWS] = 64;
        items.inventory[ItemView.POTIONS] = 3;
        items.inventory[ItemView.TOTEMS] = 1;
        items.cooldownStacks.add(new FakeItems.Stack("ender_pearl", 0));
        items.cooldownTicks.add(300);
        items.cooldownStacks.add(new FakeItems.Stack("shield", 336));
        items.cooldownTicks.add(100);
        platform.items = items;
        time = new FakeTime();
        ctx = TestContexts.context(platform, time, new FrameCounter(time), new CpsCounter(time));
        ctx.setI18n(I18n.load("en_us"));
        combo = new ComboModule();
        toggle = new ToggleSprintModule();
        FeatureRegistry reg = new FeatureRegistry();
        reg.register(combo);
        reg.register(new ItemCounterModule());
        reg.register(new CooldownsModule());
        reg.register(toggle);
        reach = new ReachModule();
        reg.register(reach);
        Profile p = new Profile();
        Anchor[] places = {Anchor.TOP_LEFT, Anchor.TOP_RIGHT, Anchor.CENTER, Anchor.BOTTOM_LEFT, Anchor.BOTTOM_RIGHT};
        String[] ids = {"combo", "item_counter", "cooldowns", "toggle_sprint", "reach"};
        for (int i = 0; i < ids.length; i++) {
            ModuleConfig c = p.module(ids[i]);
            c.setEnabled(true);
            c.setAnchor(places[i]);
        }
        renderer = TestContexts.renderer(reg, GameVersion.V26_3);
        renderer.rebuild(p);
        toggle.onConfigChanged(p.module("toggle_sprint"));
        toggle.onKey(0, true, time.now);
        canvas = new CountingCanvas();
    }

    private static long allocated() {
        return MX.getThreadAllocatedBytes(Thread.currentThread().getId());
    }

    @Test
    void steady_state_frames_ticks_and_hits_allocate_nothing() {
        for (int i = 0; i < 3000; i++) {
            combo.onAttack(9, time.now);
            reach.onReach(3.25, time.now); // M4: the same value, so the shown text stays
            renderer.tick(ctx);
            renderer.render(canvas, ctx);
        }
        int n = 20000;
        long before = allocated();
        for (int i = 0; i < n; i++) {
            renderer.render(canvas, ctx);
        }
        long frameBytes = allocated() - before;
        // Hits on the same target only raise the count, whose text is built in the tick: count the hits alone.
        before = allocated();
        for (int i = 0; i < n; i++) {
            combo.onAttack(9, time.now);
            reach.onReach(3.25, time.now);
        }
        long hitBytes = allocated() - before;
        // A combo that keeps its count: the hits stop, the time stays inside the 3 s window.
        renderer.tick(ctx);
        before = allocated();
        for (int i = 0; i < n; i++) {
            renderer.tick(ctx);
        }
        long tickBytes = allocated() - before;
        assertEquals(0, frameBytes, "allocated " + frameBytes + " bytes in " + n + " frames");
        assertEquals(0, hitBytes, "allocated " + hitBytes + " bytes in " + n + " hits");
        assertEquals(0, tickBytes, "allocated " + tickBytes + " bytes in " + n + " ticks");
        assertTrue(canvas.items >= 2 && canvas.texts > 0);
    }

    @Test
    void a_cooldown_second_change_reuses_its_cached_text() {
        for (int i = 0; i < 3000; i++) {
            renderer.tick(ctx);
            renderer.render(canvas, ctx);
        }
        // Every second from 300 down to 1 once, then again: the second pass finds every text in the cache.
        for (int t = 300; t > 0; t--) {
            items.cooldownTicks.set(0, t);
            renderer.tick(ctx);
        }
        long before = allocated();
        for (int t = 300; t > 0; t--) {
            items.cooldownTicks.set(0, t);
            renderer.tick(ctx);
        }
        long bytes = allocated() - before;
        // set() boxes ticks above 127: those Integers are the test's, about 16 bytes each.
        assertTrue(bytes <= 16L * 300, "allocated " + bytes + " bytes");
    }
}
