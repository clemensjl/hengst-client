package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Arrays;
import org.junit.jupiter.api.Test;

class HitColorTweakTest {
    private final HitColorTweak tweak = new HitColorTweak();
    private final Profile profile = new Profile();

    private void assertVanilla() {
        assertFalse(tweak.active());
        assertEquals(1f, tweak.red());
        assertEquals(0f, tweak.green());
        assertEquals(0f, tweak.blue());
        assertEquals(0.3f, tweak.alpha());
        assertEquals(0xB2FF0000, tweak.overlayTexel());
    }

    @Test void identity_options_and_versions() {
        assertEquals("hit_color", tweak.id());
        assertEquals(27, tweak.number());
        assertEquals(FeatureGroup.VISUAL, tweak.group());
        for (GameVersion v : GameVersion.values()) assertTrue(tweak.supports(v), v.id());
        OptionSpec colour = tweak.options().get(0);
        assertEquals("colour", colour.key());
        assertEquals("red", colour.defaultValue());
        assertEquals(Arrays.asList("red", "orange", "yellow", "lime", "aqua", "blue", "purple", "white"), Arrays.asList(colour.values()));
        OptionSpec opacity = tweak.options().get(1);
        assertEquals("opacity", opacity.key());
        assertEquals(30, opacity.defaultValue());
        assertEquals(2, tweak.options().size());
    }

    @Test void switched_off_or_locked_it_answers_with_the_game_colour() {
        ModuleConfig c = TweakSupport.entry(profile, tweak);
        c.setOption("colour", "blue");
        c.setEnabled(false);
        TweakSupport.apply(tweak, profile);
        assertVanilla();
        c.setEnabled(true);
        TweakSupport.apply(tweak, profile, GameVersion.V26_3, TweakSupport.LOCK_ALL);
        assertVanilla();
    }

    @Test void the_defaults_are_the_game_colour() {
        TweakSupport.entry(profile, tweak);
        TweakSupport.apply(tweak, profile);
        assertTrue(tweak.active());
        assertEquals(1f, tweak.red());
        assertEquals(0f, tweak.green());
        assertEquals(0f, tweak.blue());
        assertEquals(0.3f, tweak.alpha(), 1e-6f);
        // the modern overlay texture keeps the share of the entity's own colour in its alpha: 255 - 77 = 178
        assertEquals(0xB2FF0000, tweak.overlayTexel());
    }

    @Test void colour_and_opacity_reach_both_forms() {
        ModuleConfig c = TweakSupport.entry(profile, tweak);
        c.setOption("colour", "blue");
        c.setOption("opacity", 50);
        TweakSupport.apply(tweak, profile, GameVersion.V1_21_11, io.github.clemensjl.hengst.mod.common.feature.RestrictionPolicy.NONE);
        assertEquals(0f, tweak.red());
        assertEquals(0f, tweak.green());
        assertEquals(1f, tweak.blue());
        assertEquals(0.5f, tweak.alpha(), 1e-6f);
        assertEquals(0x7F0000FF, tweak.overlayTexel());
        c.setOption("colour", "aqua");
        c.setOption("opacity", 0);
        TweakSupport.apply(tweak, profile);
        assertEquals(0f, tweak.alpha());
        assertEquals(0xFF00FFFF, tweak.overlayTexel(), "opacity 0: the entity keeps its own colour");
        c.setOption("opacity", 100);
        TweakSupport.apply(tweak, profile);
        assertEquals(1f, tweak.alpha());
        assertEquals(0x0000FFFF, tweak.overlayTexel());
    }

    @Test void queries_allocate_nothing() {
        TweakSupport.entry(profile, tweak);
        TweakSupport.apply(tweak, profile);
        com.sun.management.ThreadMXBean mx =
                (com.sun.management.ThreadMXBean) java.lang.management.ManagementFactory.getThreadMXBean();
        long sum = 0;
        for (int i = 0; i < 1000; i++) sum += tweak.overlayTexel() + (long) tweak.alpha();
        long before = mx.getThreadAllocatedBytes(Thread.currentThread().getId());
        for (int i = 0; i < 2000; i++) sum += tweak.overlayTexel() + (long) (tweak.red() + tweak.alpha());
        long bytes = mx.getThreadAllocatedBytes(Thread.currentThread().getId()) - before;
        assertTrue(bytes < 2048, bytes + " bytes (sum " + sum + ")");
    }
}
