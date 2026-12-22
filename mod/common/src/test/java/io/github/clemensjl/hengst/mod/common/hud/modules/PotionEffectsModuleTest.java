package io.github.clemensjl.hengst.mod.common.hud.modules;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotSame;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.HengstCore;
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

class PotionEffectsModuleTest {
    @TempDir Path dir;
    FakePlatform platform;
    FakeTime time;
    HudContext ctx;
    FakeItems items;
    ModuleConfig cfg;
    PotionEffectsModule effects;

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
        effects = new PotionEffectsModule();
    }

    private FakeItems.Effect add(String name, int ticks, int amplifier) {
        FakeItems.Effect e = new FakeItems.Effect(name, ticks, amplifier);
        items.effects.add(e);
        return e;
    }

    private List<String> rows() {
        List<String> r = new ArrayList<>();
        for (int i = 0; i < effects.rowCount(); i++) {
            String name = effects.rowName(i);
            r.add(name.isEmpty() ? effects.rowTime(i) : name + " " + effects.rowTime(i));
        }
        return r;
    }

    private FakeCanvas draw() {
        FakeCanvas c = new FakeCanvas();
        effects.render(c, cfg, ctx);
        return c;
    }

    @Test
    void identity_and_default_place() {
        assertEquals("potion_effects", effects.id());
        assertEquals(5, effects.number());
        assertEquals(FeatureGroup.HUD, effects.group());
        for (GameVersion v : GameVersion.values()) {
            assertTrue(effects.supports(v), v.toString());
        }
        assertEquals(Anchor.MIDDLE_LEFT, effects.defaultAnchor());
        assertEquals(2, effects.defaultOffsetX());
        assertEquals(17, effects.defaultOffsetY());
    }

    @Test
    void effects_sorted_by_time_infinite_last() {
        add("Speed", 600, 0);
        add("Night Vision", -1, 0);
        add("Haste", 200, 0);
        add("Absorption", -1, 0);
        add("Strength", 200, 0);
        effects.tick(ctx, cfg);
        assertEquals(Arrays.asList("Haste 0:10", "Strength 0:10", "Speed 0:30", "Absorption ∞",
                "Night Vision ∞"), rows());
        items.effects.get(2).ticks = 2000;                 // Haste now outlasts Speed
        effects.tick(ctx, cfg);
        assertEquals("Strength 0:10", rows().get(0));
        assertEquals("Speed 0:30", rows().get(1));
        assertEquals("Haste 1:40", rows().get(2));
    }

    @Test
    void level_as_roman_from_two() {
        String[] expected = {"Speed", "Speed II", "Speed III", "Speed IV", "Speed V", "Speed VI", "Speed VII",
            "Speed VIII", "Speed IX", "Speed X", "Speed 11", "Speed 256"};
        int[] amplifiers = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 255};
        for (int i = 0; i < amplifiers.length; i++) {
            items.effects.clear();
            add("Speed", 100, amplifiers[i]);
            effects.tick(ctx, cfg);
            assertEquals(expected[i], effects.rowName(0), "amplifier " + amplifiers[i]);
        }
    }

    @Test
    void duration_formats() {
        FakeItems.Effect e = add("Speed", 0, 0);
        int[] ticks = {0, 19, 20, 59 * 20 + 19, 60 * 20, 9 * 60 * 20 + 5 * 20, 3599 * 20, 3600 * 20, 3600 * 20 + 61 * 20,
            100 * 3600 * 20};
        String[] shown = {"0:00", "0:00", "0:01", "0:59", "1:00", "9:05", "59:59", "1:00:00", "1:01:01", "100:00:00"};
        for (int i = 0; i < ticks.length; i++) {
            e.ticks = ticks[i];
            effects.tick(ctx, cfg);
            assertEquals(shown[i], effects.rowTime(0), ticks[i] + " ticks");
        }
        e.ticks = -1;
        effects.tick(ctx, cfg);
        assertEquals("∞", effects.rowTime(0), "modern versions show the infinity sign");
        platform.version = GameVersion.V1_8_9;
        PotionEffectsModule legacy = new PotionEffectsModule();
        legacy.tick(ctx, cfg);
        assertEquals("**:**", legacy.rowTime(0), "1.8.9 shows what its inventory shows");
    }

    @Test
    void full_rows_draw_icon_name_and_time() {
        add("Speed", 600, 1);
        add("Haste", 200, 0);
        effects.tick(ctx, cfg);
        FakeCanvas c = draw();
        List<String> drawn = c.calls.stream().filter(s -> !s.startsWith("fill")).collect(Collectors.toList());
        // row height 18 (the icon), text centred: (18 - 9) / 2 = 4; name after icon and a 2 px gap, time 4 px later
        assertEquals(Arrays.asList(
                "icon Haste 2 2", "text Haste 22 6 ffffffff true", "text 0:10 56 6 ffffffff true",
                "icon Speed 2 20", "text Speed II 22 24 ffffffff true", "text 0:30 74 24 ffffffff true"), drawn);
        assertEquals(2 + 18 + 2 + 48 + 4 + 24 + 2, effects.width(c, cfg), "widest row: Speed II 0:30");
        assertEquals(2 + 2 * 18 + 2, effects.height(c, cfg));
    }

    @Test
    void compact_style_drops_the_name() {
        add("Speed", 600, 1);
        cfg.setOption("style", "compact");
        effects.tick(ctx, cfg);
        assertEquals(Arrays.asList("0:30"), rows());
        FakeCanvas c = draw();
        assertTrue(c.calls.contains("text 0:30 22 6 ffffffff true"), c.calls.toString());
        assertEquals(2 + 18 + 2 + 24 + 2, effects.width(c, cfg));
        cfg.setOption("style", "full");
        effects.tick(ctx, cfg);
        assertEquals(Arrays.asList("Speed II 0:30"), rows());
    }

    @Test
    void no_effect_has_no_size() {
        effects.tick(ctx, cfg);
        FakeCanvas c = draw();
        assertEquals(0, effects.width(c, cfg));
        assertEquals(0, effects.height(c, cfg));
        assertTrue(c.calls.isEmpty());
        add("Speed", 600, 0);
        effects.tick(ctx, cfg);
        assertTrue(effects.height(c, cfg) > 0);
        platform.inWorld = false;
        effects.tick(ctx, cfg);
        assertEquals(0, effects.rowCount());
    }

    @Test
    void names_rebuilt_only_when_the_effect_set_changes() {
        FakeItems.Effect speed = add("Speed", 6000, 1);
        add("Haste", 4000, 0);
        effects.tick(ctx, cfg);
        assertEquals(2, items.nameCalls);
        String name = effects.rowName(1);
        for (int i = 0; i < 200; i++) {
            for (FakeItems.Effect e : items.effects) {
                e.ticks--;
            }
            effects.tick(ctx, cfg);
        }
        assertEquals(2, items.nameCalls, "time passing does not ask for names");
        assertSame(name, effects.rowName(1));
        add("Jump Boost", 100, 0);
        effects.tick(ctx, cfg);
        assertEquals(3, items.nameCalls, "only the new effect is named");
        items.effects.remove(0);
        effects.tick(ctx, cfg);
        assertEquals(3, items.nameCalls, "a removed effect needs no name");
        assertEquals(Arrays.asList("Jump Boost", "Haste"),
                Arrays.asList(effects.rowName(0), effects.rowName(1)));
        items.effects.clear();
        items.effects.add(speed);                          // the same handle again after it was gone
        effects.tick(ctx, cfg);
        assertEquals(4, items.nameCalls);
        speed.amplifier = 2;                               // the game raised the level of the running effect
        effects.tick(ctx, cfg);
        assertEquals("Speed III", effects.rowName(0));
    }

    @Test
    void seconds_text_once_per_second() {
        FakeItems.Effect e = add("Speed", 1200, 0);
        effects.tick(ctx, cfg);
        String last = effects.rowTime(0);
        int changes = 0;
        for (int i = 0; i < 100; i++) {
            e.ticks--;
            effects.tick(ctx, cfg);
            if (effects.rowTime(0) != last) {
                last = effects.rowTime(0);
                changes++;
            }
        }
        assertEquals(5, changes, "100 ticks are 5 seconds");
        assertEquals("0:55", last);
    }

    @Test
    void hide_vanilla_option_only_on_modern_versions() {
        List<String> legacy = effects.options(GameVersion.V1_8_9).stream().map(OptionSpec::key).collect(Collectors.toList());
        assertEquals(Arrays.asList("style"), legacy);
        for (GameVersion v : new GameVersion[] {GameVersion.V1_21_11, GameVersion.V26_3}) {
            List<OptionSpec> o = effects.options(v);
            assertEquals(Arrays.asList("style", "hide_vanilla"), o.stream().map(OptionSpec::key).collect(Collectors.toList()));
            assertEquals(Boolean.TRUE, o.get(1).defaultValue());
        }
        assertEquals(Arrays.asList("full", "compact"), Arrays.asList(effects.options().get(0).values()));
        assertEquals("full", effects.options().get(0).defaultValue());
    }

    @Test
    void the_core_hides_vanilla_effects_only_while_the_module_runs_with_the_option_on_a_modern_version() {
        HengstCore core = HengstCore.start(platform, time);
        assertFalse(core.hideVanillaEffects(), "off at first start");
        core.activeProfile().module("potion_effects").setEnabled(true);
        core.applyConfigForTest();
        assertTrue(core.hideVanillaEffects());
        core.activeProfile().module("potion_effects").setOption("hide_vanilla", false);
        core.applyConfigForTest();
        assertFalse(core.hideVanillaEffects());

        FakePlatform old = new FakePlatform(dir.resolve("old"));
        old.version = GameVersion.V1_8_9;
        HengstCore legacy = HengstCore.start(old, time);
        legacy.activeProfile().module("potion_effects").setEnabled(true);
        legacy.applyConfigForTest();
        assertFalse(legacy.hideVanillaEffects(), "1.8.9 has no vanilla effect HUD");
    }

    // ---- allocation, exact under -Xint ----

    private static final com.sun.management.ThreadMXBean MX =
            (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();

    private static long allocated() {
        return MX.getThreadAllocatedBytes(Thread.currentThread().getId());
    }

    /**
     * Every effect's shown second changes on the same tick here: three Strings "m:ss" of 4 Latin-1 chars, each a
     * 24-byte String plus a byte[4] of 24 bytes = 48, so 144; with 16 bytes of slack a fourth String breaks the bound.
     */
    private static final long THREE_TIME_STRINGS = 3 * (24 + ((16 + 4 + 7) & ~7)) + 16;

    private HudRenderer renderer() {
        FeatureRegistry reg = new FeatureRegistry();
        reg.register(effects);
        Profile p = new Profile();
        ModuleConfig c = p.module("potion_effects");
        c.setEnabled(true);
        c.setAnchor(Anchor.MIDDLE_LEFT);
        HudRenderer r = TestContexts.renderer(reg, GameVersion.V1_21_11);
        r.rebuild(p);
        return r;
    }

    @Tag("interpreted")
    @Test
    void running_effects_allocate_only_their_new_seconds_and_frames_nothing() {
        add("Speed", 9 * 60 * 20, 1);                      // 9:00, 8:00, 7:00: every shown second has 4 chars
        add("Haste", 8 * 60 * 20, 0);
        add("Strength", 7 * 60 * 20, 2);
        add("Night Vision", -1, 0);
        HudRenderer r = renderer();
        CountingCanvas canvas = new CountingCanvas();
        for (int i = 0; i < 3000; i++) {                   // warm-up: 150 seconds pass
            for (FakeItems.Effect e : items.effects) {
                if (e.ticks > 0) {
                    e.ticks--;
                }
            }
            r.tick(ctx);
            r.render(canvas, ctx);
        }
        long frameBytes = 0;
        long quiet = 0;
        long maxChange = 0;
        int changes = 0;
        for (int i = 0; i < 2000; i++) {
            for (FakeItems.Effect e : items.effects) {
                if (e.ticks > 0) {
                    e.ticks--;
                }
            }
            long before = allocated();
            r.tick(ctx);
            long used = allocated() - before;
            if (items.effects.get(0).ticks % 20 == 19) {
                changes++;
                maxChange = Math.max(maxChange, used);
            } else {
                quiet += used;
            }
            before = allocated();
            r.render(canvas, ctx);
            frameBytes += allocated() - before;
        }
        assertTrue(changes >= 90, "changes " + changes);
        assertEquals(4, effects.rowCount());
        assertEquals(0, quiet, "ticks without a new second allocated " + quiet + " bytes");
        assertTrue(maxChange <= THREE_TIME_STRINGS, "a new second allocated " + maxChange + " bytes");
        assertEquals(0, frameBytes, "frames allocated " + frameBytes + " bytes");
        assertNotSame(null, effects.rowTime(0));
    }

    @Tag("interpreted")
    @Test
    void a_steady_effect_set_allocates_nothing() {
        add("Night Vision", -1, 0);
        add("Conduit Power", -1, 1);
        HudRenderer r = renderer();
        CountingCanvas canvas = new CountingCanvas();
        for (int i = 0; i < 3000; i++) {
            r.tick(ctx);
            r.render(canvas, ctx);
        }
        long before = allocated();
        for (int i = 0; i < 20000; i++) {
            r.tick(ctx);
            r.render(canvas, ctx);
        }
        assertEquals(0, allocated() - before);
        assertEquals(2 * 23000, canvas.effectIcons);
    }
}
