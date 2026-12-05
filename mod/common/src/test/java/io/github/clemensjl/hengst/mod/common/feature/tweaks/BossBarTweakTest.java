package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import org.junit.jupiter.api.Test;

class BossBarTweakTest {
    private final BossBarTweak tweak = new BossBarTweak();
    private final Profile profile = new Profile();

    private void assertVanilla() {
        assertFalse(tweak.active());
        assertEquals(1.0f, tweak.scale());
        assertEquals(0, tweak.offsetY());
        assertFalse(tweak.hidden());
        assertEquals(0f, tweak.translateX(320));
        assertEquals(0f, tweak.translateY());
    }

    private ModuleConfig changedEntry() {
        ModuleConfig c = TweakSupport.entry(profile, tweak);
        c.setOption("scale", 0.5);
        c.setOption("offset_y", 20);
        c.setOption("hidden", true);
        return c;
    }

    @Test void identity_and_versions() {
        assertEquals("boss_bar", tweak.id());
        assertEquals(18, tweak.number());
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
        TweakSupport.apply(tweak, profile, GameVersion.V26_3, TweakSupport.LOCK_ALL);
        assertVanilla();
    }

    @Test void defaults_change_nothing_while_on() {
        TweakSupport.entry(profile, tweak);
        TweakSupport.apply(tweak, profile);
        assertTrue(tweak.active());
        assertEquals(1.0f, tweak.scale());
        assertFalse(tweak.hidden());
        assertEquals(0f, tweak.translateX(320));
        assertEquals(0f, tweak.translateY());
    }

    @Test void scale_keeps_the_top_centre_in_place_and_the_offset_moves_down() {
        ModuleConfig c = changedEntry();
        c.setOption("hidden", false);
        TweakSupport.apply(tweak, profile);
        assertEquals(0.5f, tweak.scale());
        assertEquals(80f, tweak.translateX(320));                     // centre 160 stays at 160
        assertEquals(160f, tweak.translateX(320) + tweak.scale() * 160, 0.001f);
        assertEquals(20f, tweak.translateY());
        assertFalse(tweak.hidden());
    }

    @Test void hidden_hides_and_the_offset_is_clamped() {
        ModuleConfig c = changedEntry();
        c.setOption("offset_y", 400);
        TweakSupport.apply(tweak, profile);
        assertTrue(tweak.hidden());
        assertEquals(100, tweak.offsetY());
    }
}
