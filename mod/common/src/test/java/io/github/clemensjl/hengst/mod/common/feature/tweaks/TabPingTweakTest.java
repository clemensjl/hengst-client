package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import org.junit.jupiter.api.Test;

class TabPingTweakTest {
    private final TabPingTweak tweak = new TabPingTweak();
    private final Profile profile = new Profile();

    @Test void identity_and_versions() {
        assertEquals("tab_ping", tweak.id());
        assertEquals(19, tweak.number());
        assertEquals(FeatureGroup.HUD, tweak.group());
        for (GameVersion v : GameVersion.values()) assertTrue(tweak.supports(v), v.id());
    }

    @Test void tab_ping_text_cache_and_colour_thresholds() {
        TweakSupport.entry(profile, tweak);
        TweakSupport.apply(tweak, profile);
        assertTrue(tweak.active());
        assertEquals(0, tweak.textsBuilt());
        String first = tweak.text(42);
        assertEquals("42", first);
        assertEquals(1, tweak.textsBuilt());
        assertSame(first, tweak.text(42));                              // cached: built once per value
        assertEquals("9999", tweak.text(9999));
        assertEquals("1", tweak.text(1));
        assertEquals(3, tweak.textsBuilt());
        tweak.text(42); tweak.text(9999); tweak.text(1);
        assertEquals(3, tweak.textsBuilt());
        assertEquals(TabPingTweak.GREEN, tweak.colour(1));
        assertEquals(TabPingTweak.GREEN, tweak.colour(149));
        assertEquals(TabPingTweak.YELLOW, tweak.colour(150));
        assertEquals(TabPingTweak.YELLOW, tweak.colour(299));
        assertEquals(TabPingTweak.RED, tweak.colour(300));
        assertEquals(TabPingTweak.RED, tweak.colour(20000));
    }

    @Test void without_colour_every_number_is_white() {
        TweakSupport.entry(profile, tweak).setOption("colour", false);
        TweakSupport.apply(tweak, profile);
        assertEquals(TabPingTweak.WHITE, tweak.colour(20));
        assertEquals(TabPingTweak.WHITE, tweak.colour(500));
        assertEquals(TabPingTweak.WHITE, tweak.colour(0));
    }

    @Test void ping_zero_or_less_is_unknown() {
        TweakSupport.entry(profile, tweak);
        TweakSupport.apply(tweak, profile);
        assertEquals("?", tweak.text(0));
        assertEquals("?", tweak.text(-1));
        assertEquals("?", tweak.text(Integer.MIN_VALUE));
        assertEquals(TabPingTweak.GREY, tweak.colour(0));
        assertEquals(TabPingTweak.GREY, tweak.colour(-1));
        assertEquals(0, tweak.textsBuilt());
    }

    @Test void a_ping_above_the_cache_shows_a_fixed_text() {
        TweakSupport.entry(profile, tweak);
        TweakSupport.apply(tweak, profile);
        assertEquals("9999+", tweak.text(10000));
        assertSame(tweak.text(10000), tweak.text(Integer.MAX_VALUE));
        assertEquals(0, tweak.textsBuilt());
    }

    @Test void a_lock_switches_it_off_without_a_special_case() {
        TweakSupport.entry(profile, tweak);
        TweakSupport.apply(tweak, profile, GameVersion.V1_21_11, TweakSupport.LOCK_ALL);
        assertFalse(tweak.active());
    }
}
