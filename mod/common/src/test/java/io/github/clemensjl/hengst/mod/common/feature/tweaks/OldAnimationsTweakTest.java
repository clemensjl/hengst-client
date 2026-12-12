package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.RestrictionPolicy;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import org.junit.jupiter.api.Test;

class OldAnimationsTweakTest {
    private final OldAnimationsTweak tweak = new OldAnimationsTweak();
    private final Profile profile = new Profile();

    @Test void identity_options_and_only_1_8_9() {
        assertEquals("old_animations", tweak.id());
        assertEquals(30, tweak.number());
        assertEquals(FeatureGroup.VISUAL, tweak.group());
        assertTrue(tweak.supports(GameVersion.V1_8_9));
        assertFalse(tweak.supports(GameVersion.V1_21_11), "no sword blocking from 1.9 on");
        assertFalse(tweak.supports(GameVersion.V26_3));
        assertEquals(1, tweak.options().size());
        assertEquals("block_hit", tweak.options().get(0).key());
        assertEquals(Boolean.TRUE, tweak.options().get(0).defaultValue());
    }

    @Test void off_or_locked_the_game_animates_as_usual() {
        ModuleConfig c = TweakSupport.entry(profile, tweak);
        c.setEnabled(false);
        TweakSupport.apply(tweak, profile);
        assertFalse(tweak.swingWhileBlocking());
        c.setEnabled(true);
        TweakSupport.apply(tweak, profile, GameVersion.V1_8_9, TweakSupport.LOCK_ALL);
        assertFalse(tweak.swingWhileBlocking());
    }

    @Test void on_it_swings_while_blocking_unless_the_option_is_off() {
        ModuleConfig c = TweakSupport.entry(profile, tweak);
        TweakSupport.apply(tweak, profile, GameVersion.V1_8_9, RestrictionPolicy.NONE);
        assertTrue(tweak.swingWhileBlocking());
        c.setOption("block_hit", false);
        TweakSupport.apply(tweak, profile);
        assertFalse(tweak.swingWhileBlocking());
    }

    @Test void a_modern_version_never_switches_it_on() {
        TweakSupport.entry(profile, tweak);
        TweakSupport.apply(tweak, profile, GameVersion.V1_21_11, RestrictionPolicy.NONE);
        assertFalse(tweak.swingWhileBlocking());
    }
}
