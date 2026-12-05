package io.github.clemensjl.hengst.mod.common.hud.modules;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.FeatureRegistry;
import io.github.clemensjl.hengst.mod.common.hud.CpsCounter;
import io.github.clemensjl.hengst.mod.common.hud.FrameCounter;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.hud.HudRenderer;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.testutil.CountingCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import io.github.clemensjl.hengst.mod.common.testutil.TestContexts;
import java.lang.management.ManagementFactory;
import java.nio.file.Path;
import java.util.Arrays;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Tag;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class ResourcePackModuleTest {
    @TempDir Path dir;
    FakePlatform platform;
    FakeTime time;
    HudContext ctx;
    ModuleConfig cfg;
    ResourcePackModule pack;

    @BeforeEach
    void setUp() {
        platform = new FakePlatform(dir);
        platform.inWorld = true;
        time = new FakeTime();
        ctx = TestContexts.context(platform, time, new FrameCounter(time), new CpsCounter(time));
        cfg = ModuleConfig.defaults();
        pack = new ResourcePackModule();
    }

    private void packs(String... names) {
        platform.packs.clear();
        platform.packs.addAll(Arrays.asList(names));
        platform.packGeneration++;
    }

    @Test
    void identity_options_and_default_place() {
        assertEquals("resource_pack", pack.id());
        assertEquals(16, pack.number());
        assertEquals(FeatureGroup.HUD, pack.group());
        for (GameVersion v : GameVersion.values()) {
            assertTrue(pack.supports(v), v.toString());
        }
        assertEquals(Anchor.TOP_RIGHT, pack.defaultAnchor());
        assertEquals(-2, pack.defaultOffsetX());
        assertEquals(108, pack.defaultOffsetY());
        assertEquals(1, pack.options().size());
        assertEquals("show_count", pack.options().get(0).key());
        assertEquals(Boolean.TRUE, pack.options().get(0).defaultValue());
    }

    @Test
    void pack_shows_top_pack_and_count() {
        packs("Faithful 32x", "Fresh Animations", "Programmer Art");
        pack.tick(ctx, cfg);
        assertEquals("Pack: Faithful 32x (+2)", pack.text());
        cfg.setOption("show_count", false);
        pack.tick(ctx, cfg);
        assertEquals("Pack: Faithful 32x", pack.text());
        cfg.setOption("show_count", true);
        packs("Faithful 32x");
        pack.tick(ctx, cfg);
        assertEquals("Pack: Faithful 32x", pack.text(), "a single pack has no count");
    }

    @Test
    void no_pack_has_no_size() {
        pack.tick(ctx, cfg);
        FakeCanvas c = new FakeCanvas();
        assertEquals("", pack.text());
        assertEquals(0, pack.width(c, cfg));
        packs("Faithful");
        pack.tick(ctx, cfg);
        assertTrue(pack.width(c, cfg) > 0);
        packs();
        pack.tick(ctx, cfg);
        assertEquals("", pack.text());
        assertEquals(0, pack.width(c, cfg));
    }

    @Test
    void formatting_codes_are_removed_and_long_names_cut() {
        packs("§6§lFaithful §r32x§");
        pack.tick(ctx, cfg);
        assertEquals("Pack: Faithful 32x", pack.text(), "the sign and its code letter go, a trailing sign too");
        packs("aaaaaaaaaa bbbbbbbbbb cccccccccc dddddddddd eeeeeeeeee", "Other");
        pack.tick(ctx, cfg);
        assertEquals("Pack: aaaaaaaaaa bbbbbbbb..dddddddd eeeeeeeeee (+1)", pack.text());
        assertEquals("Pack: ".length() + 40 + " (+1)".length(), pack.text().length());
        packs("😀😀😀😀😀😀😀😀😀😀"
                + "😀😀😀😀😀😀😀😀😀😀"
                + "😀😀😀😀😀");  // 25 emoji, 50 chars
        pack.tick(ctx, cfg);
        String t = pack.text();
        for (int i = 0; i < t.length(); i++) {
            char ch = t.charAt(i);
            if (Character.isHighSurrogate(ch)) {
                assertTrue(i + 1 < t.length() && Character.isLowSurrogate(t.charAt(i + 1)), "split pair at " + i);
            } else if (Character.isLowSurrogate(ch)) {
                assertTrue(i > 0 && Character.isHighSurrogate(t.charAt(i - 1)), "split pair at " + i);
            }
        }
    }

    @Test
    void names_read_only_on_new_generation() {
        packs("Faithful", "Other");
        pack.tick(ctx, cfg);
        assertEquals(1, platform.packNameCalls);
        String shown = pack.text();
        for (int i = 0; i < 1000; i++) {
            pack.tick(ctx, cfg);
        }
        assertEquals(1, platform.packNameCalls, "no polling per tick");
        assertSame(shown, pack.text());
        platform.packs.set(0, "Changed");                 // without a reload the game has not changed its packs
        pack.tick(ctx, cfg);
        assertEquals("Pack: Faithful (+1)", pack.text());
        platform.packGeneration++;
        pack.tick(ctx, cfg);
        assertEquals(2, platform.packNameCalls);
        assertEquals("Pack: Changed (+1)", pack.text());
        cfg.setOption("show_count", false);                // an option change rebuilds from the names read before
        pack.tick(ctx, cfg);
        assertEquals(2, platform.packNameCalls);
        assertEquals("Pack: Changed", pack.text());
    }

    @Test
    void outside_a_world_nothing_is_shown_and_the_names_stay_known() {
        packs("Faithful");
        pack.tick(ctx, cfg);
        platform.inWorld = false;
        pack.tick(ctx, cfg);
        assertEquals("", pack.text());
        platform.inWorld = true;
        pack.tick(ctx, cfg);
        assertEquals("Pack: Faithful", pack.text());
        assertEquals(1, platform.packNameCalls);
    }

    // ---- allocation, exact under -Xint ----

    private static final com.sun.management.ThreadMXBean MX =
            (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();

    private static long allocated() {
        return MX.getThreadAllocatedBytes(Thread.currentThread().getId());
    }

    @Tag("interpreted")
    @Test
    void steady_state_allocates_nothing_in_frames_and_ticks() {
        packs("Faithful 32x", "Fresh Animations");
        ResourcePackModule m = new ResourcePackModule();
        FeatureRegistry reg = new FeatureRegistry();
        reg.register(m);
        Profile p = new Profile();
        ModuleConfig c = p.module("resource_pack");
        c.setEnabled(true);
        c.setAnchor(Anchor.TOP_RIGHT);
        HudRenderer r = TestContexts.renderer(reg, GameVersion.V1_21_11);
        r.rebuild(p);
        CountingCanvas canvas = new CountingCanvas();
        for (int i = 0; i < 3000; i++) {
            r.tick(ctx);
            r.render(canvas, ctx);
        }
        long tickBytes = 0;
        long frameBytes = 0;
        for (int i = 0; i < 20000; i++) {
            long before = allocated();
            r.tick(ctx);
            tickBytes += allocated() - before;
            before = allocated();
            r.render(canvas, ctx);
            frameBytes += allocated() - before;
        }
        assertEquals("Pack: Faithful 32x (+1)", m.text());
        assertEquals(0, tickBytes, "ticks allocated " + tickBytes + " bytes");
        assertEquals(0, frameBytes, "frames allocated " + frameBytes + " bytes");
        assertTrue(canvas.texts > 0);
    }
}
