package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import org.junit.jupiter.api.Test;

class ScoreboardTweakTest {
    private final ScoreboardTweak tweak = new ScoreboardTweak();
    private final Profile profile = new Profile();

    private void assertVanilla() {
        assertFalse(tweak.active());
        assertEquals(1.0f, tweak.scale());
        assertEquals(0, tweak.offsetY());
        assertFalse(tweak.hidesNumbers());
        assertEquals(0x50000000, tweak.background(0x50000000));
        assertEquals(0x66123456, tweak.background(0x66123456));
        assertEquals(0f, tweak.translateX(320));
        assertEquals(0f, tweak.translateY(240));
    }

    private ModuleConfig changedEntry() {
        ModuleConfig c = TweakSupport.entry(profile, tweak);
        c.setOption("scale", 0.5);
        c.setOption("offset_y", 40);
        c.setOption("hide_numbers", true);
        c.setOption("background", 60);
        return c;
    }

    @Test void identity_and_versions() {
        assertEquals("scoreboard", tweak.id());
        assertEquals(17, tweak.number());
        assertEquals(FeatureGroup.HUD, tweak.group());
        for (GameVersion v : GameVersion.values()) assertTrue(tweak.supports(v), v.id());
    }

    @Test void switched_off_it_keeps_the_game_values() {
        changedEntry().setEnabled(false);
        TweakSupport.apply(tweak, profile);
        assertVanilla();
    }

    @Test void a_lock_switches_it_off_without_a_special_case() {
        changedEntry();
        TweakSupport.apply(tweak, profile, GameVersion.V1_21_11, TweakSupport.LOCK_ALL);
        assertVanilla();
    }

    @Test void defaults_change_nothing_while_on() {
        TweakSupport.entry(profile, tweak);
        TweakSupport.apply(tweak, profile);
        assertTrue(tweak.active());
        assertEquals(1.0f, tweak.scale());
        assertEquals(0, tweak.offsetY());
        assertFalse(tweak.hidesNumbers());
        // the default opacity is the game's own: its colours pass unchanged, on 1.8.9 (0x50/0x60) and modern (30/40 %)
        assertEquals(0x50000000, tweak.background(0x50000000));
        assertEquals(0x60000000, tweak.background(0x60000000));
        assertEquals(0x4C000000, tweak.background(0x4C000000));
        assertEquals(0f, tweak.translateX(320));
        assertEquals(0f, tweak.translateY(240));
    }

    @Test void scale_and_offset_keep_the_right_edge_middle_in_place_and_move_down() {
        changedEntry();
        TweakSupport.apply(tweak, profile);
        assertEquals(0.5f, tweak.scale());
        assertEquals(40, tweak.offsetY());
        assertTrue(tweak.hidesNumbers());
        // x' = tx + s * x: the right edge (320) stays at 320, the middle (120) moves down by the offset only
        assertEquals(160f, tweak.translateX(320));
        assertEquals(100f, tweak.translateY(240));
        assertEquals(320f, tweak.translateX(320) + tweak.scale() * 320, 0.001f);
        assertEquals(160f, tweak.translateY(240) + tweak.scale() * 120, 0.001f);
    }

    @Test void background_scales_the_game_alpha_and_keeps_the_colour() {
        ModuleConfig c = changedEntry();
        TweakSupport.apply(tweak, profile);
        assertEquals(0xA0000000, tweak.background(0x50000000));       // 60 % is twice the game's 30 %
        assertEquals(0x98123456, tweak.background(0x4C123456));
        c.setOption("background", 0);
        TweakSupport.apply(tweak, profile);
        assertEquals(0x00123456, tweak.background(0x4C123456));
        c.setOption("background", 100);
        TweakSupport.apply(tweak, profile);
        assertEquals(0xFF000000, tweak.background(0x50000000));       // clamped at opaque
        assertEquals(0xFF000000, tweak.background(0x66000000));
    }

    @Test void out_of_range_values_are_clamped() {
        ModuleConfig c = TweakSupport.entry(profile, tweak);
        c.setOption("scale", 9.0);
        c.setOption("offset_y", -500);
        TweakSupport.apply(tweak, profile);
        assertEquals(1.5f, tweak.scale());
        assertEquals(-100, tweak.offsetY());
    }
}
