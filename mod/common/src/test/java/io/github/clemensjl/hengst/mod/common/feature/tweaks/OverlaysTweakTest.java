package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import org.junit.jupiter.api.Test;

class OverlaysTweakTest {
    private final OverlaysTweak tweak = new OverlaysTweak();
    private final Profile profile = new Profile();

    private static List<String> keys(List<OptionSpec> specs) {
        List<String> out = new ArrayList<String>();
        for (OptionSpec s : specs) out.add(s.key());
        return out;
    }

    private void assertVanilla() {
        assertFalse(tweak.active());
        assertEquals(0f, tweak.fireOffset());
        assertFalse(tweak.hidesFire(true));
        assertFalse(tweak.hidesPumpkin());
        assertEquals(0f, tweak.shieldOffset());
    }

    private ModuleConfig changedEntry() {
        ModuleConfig c = TweakSupport.entry(profile, tweak);
        c.setOption("fire_offset", 0.15);
        c.setOption("fire_hidden", true);
        c.setOption("shield_offset", 0.05);
        return c;
    }

    @Test void identity_and_versions() {
        assertEquals("overlays", tweak.id());
        assertEquals(38, tweak.number());
        assertEquals(FeatureGroup.VISUAL, tweak.group());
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

    @Test void defaults_lower_fire_and_shield_and_hide_the_pumpkin() {
        TweakSupport.entry(profile, tweak);
        TweakSupport.apply(tweak, profile, GameVersion.V26_3, io.github.clemensjl.hengst.mod.common.feature.RestrictionPolicy.NONE);
        assertTrue(tweak.active());
        assertEquals(0.1f, tweak.fireOffset());
        assertFalse(tweak.hidesFire(true));
        assertTrue(tweak.hidesPumpkin());
        assertEquals(0.05f, tweak.shieldOffset());
    }

    @Test void fire_hidden_requires_fire_resistance() {
        changedEntry();
        TweakSupport.apply(tweak, profile);
        assertTrue(tweak.hidesFire(true));
        assertFalse(tweak.hidesFire(false), "without fire resistance the fire is the game's warning of own damage");
        assertEquals(0.15f, tweak.fireOffset());
    }

    /**
     * Measured at FOV 70: on 1.21.11 the fire overlay leaves the view entirely from 0.3 on; on 1.8.9 at 0.2 it lies
     * at the hotbar and is invisible in some flame frames, so the range ends at 0.15 on every version.
     */
    @Test void fire_offset_range_keeps_the_fire_visible() {
        assertEquals(0.1f, OverlaysTweak.FIRE_OFFSET.defaultValue());
        assertEquals(0f, OverlaysTweak.FIRE_OFFSET.min());
        assertEquals(0.15f, OverlaysTweak.FIRE_OFFSET.max());
    }

    @Test void a_stored_fire_offset_above_the_range_is_limited_to_its_maximum() {
        TweakSupport.entry(profile, tweak).setOption("fire_offset", 0.2);
        TweakSupport.apply(tweak, profile);
        assertEquals(0.15f, tweak.fireOffset());
    }

    /** Measured on 1.21.11: shield area above the hotbar 76 % at 0.05, 51 % at 0.1, 26 % at 0.2, 0 % at 0.3. */
    @Test void shield_offset_range_keeps_most_of_the_shield_visible() {
        assertEquals(0.05f, OverlaysTweak.SHIELD_OFFSET.defaultValue());
        assertEquals(0f, OverlaysTweak.SHIELD_OFFSET.min());
        assertEquals(0.05f, OverlaysTweak.SHIELD_OFFSET.max());
    }

    @Test void a_stored_shield_offset_above_the_range_is_limited_to_its_maximum() {
        TweakSupport.entry(profile, tweak).setOption("shield_offset", 0.3);
        TweakSupport.apply(tweak, profile);
        assertEquals(0.05f, tweak.shieldOffset());
    }

    @Test void shield_option_only_on_modern() {
        assertEquals(Arrays.asList("fire_offset", "fire_hidden", "pumpkin_hidden", "shield_offset"), keys(tweak.options()));
        assertEquals(Arrays.asList("fire_offset", "fire_hidden", "pumpkin_hidden"), keys(tweak.options(GameVersion.V1_8_9)));
        assertEquals(keys(tweak.options()), keys(tweak.options(GameVersion.V1_21_11)));
        assertEquals(keys(tweak.options()), keys(tweak.options(GameVersion.V26_3)));
    }

    @Test void out_of_range_offsets_are_clamped() {
        ModuleConfig c = TweakSupport.entry(profile, tweak);
        c.setOption("fire_offset", 3.0);
        c.setOption("shield_offset", -1.0);
        TweakSupport.apply(tweak, profile);
        assertEquals(0.15f, tweak.fireOffset());
        assertEquals(0f, tweak.shieldOffset());
    }
}
