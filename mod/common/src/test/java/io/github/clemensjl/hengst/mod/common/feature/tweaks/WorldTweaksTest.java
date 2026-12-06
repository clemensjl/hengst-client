package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.DefaultKey;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import org.junit.jupiter.api.Test;

/**
 * M5: fullbright (25), block outline (29), item physics (31), particles (32), time (33), weather (34), TNT countdown
 * (37) and chunk borders (49). Every query answers the game's value while inactive (off, unsupported or locked).
 */
class WorldTweaksTest {
    private static void on(VanillaTweak t, Profile p) {
        TweakSupport.entry(p, t);
        TweakSupport.apply(t, p);
    }

    private static void locked(VanillaTweak t, Profile p) {
        TweakSupport.apply(t, p, GameVersion.V1_21_11, TweakSupport.LOCK_ALL);
    }

    @Test void the_ids_numbers_and_versions() {
        VanillaTweak[] all = {new FullbrightTweak(), new BlockOutlineTweak(), new ItemPhysicsTweak(),
                new ParticlesTweak(), new TimeTweak(), new WeatherTweak(), new TntCountdownTweak(),
                new ChunkBordersTweak()};
        String[] ids = {"fullbright", "block_outline", "item_physics", "particles", "time", "weather", "tnt_countdown",
                "chunk_borders"};
        int[] numbers = {25, 29, 31, 32, 33, 34, 37, 49};
        for (int i = 0; i < all.length; i++) {
            assertEquals(ids[i], all[i].id());
            assertEquals(numbers[i], all[i].number());
            for (GameVersion v : GameVersion.values()) assertTrue(all[i].supports(v), ids[i] + " on " + v.id());
        }
    }

    @Test void fullbright_raises_the_night_vision_factor_to_its_strength() {
        FullbrightTweak t = new FullbrightTweak();
        Profile p = new Profile();
        assertEquals(0.3f, t.nightVision(0.3f));
        on(t, p);
        assertEquals(1.0f, t.nightVision(0f), "strength 100 by default");
        p.module("fullbright").setOption("strength", 60);
        TweakSupport.apply(t, p);
        assertEquals(0.6f, t.nightVision(0f), 1e-6f);
        assertEquals(0.8f, t.nightVision(0.8f), "a stronger potion stays");
        p.module("fullbright").setOption("strength", 0);
        TweakSupport.apply(t, p);
        assertEquals(0.25f, t.nightVision(0.25f));
        p.module("fullbright").setOption("strength", 60);
        locked(t, p);
        assertEquals(0f, t.nightVision(0f));
    }

    @Test void block_outline_keeps_the_games_outline_by_default_and_recolours() {
        BlockOutlineTweak t = new BlockOutlineTweak();
        Profile p = new Profile();
        int vanilla = 0x66000000; // black at 102/255, the modern games' outline
        assertEquals(vanilla, t.color(vanilla));
        on(t, p);
        assertEquals(vanilla, t.color(vanilla), "colour 'game' at opacity 40: the game's outline");
        p.module("block_outline").setOption("colour", "red");
        p.module("block_outline").setOption("opacity", 100);
        TweakSupport.apply(t, p);
        assertEquals(0xFFFF0000, t.color(vanilla));
        p.module("block_outline").setOption("colour", "game");
        p.module("block_outline").setOption("opacity", 10);
        TweakSupport.apply(t, p);
        assertEquals(0x1AABCDEF, t.color(0xFFABCDEF), "the game's colour, own opacity");
        locked(t, p);
        assertEquals(0xFFABCDEF, t.color(0xFFABCDEF));
    }

    @Test void item_physics_rests_items_at_their_own_angle_and_lays_flat_items_down() {
        ItemPhysicsTweak t = new ItemPhysicsTweak();
        Profile p = new Profile();
        assertFalse(t.resting());
        assertEquals(2.5f, t.spin(2.5f, 1.0f));
        assertFalse(t.layFlat(false));
        on(t, p);
        assertTrue(t.resting());
        assertEquals(1.0f, t.spin(2.5f, 1.0f), "no spin: the item's own fixed angle");
        assertTrue(t.layFlat(false), "a flat item lies down");
        assertFalse(t.layFlat(true), "a block keeps standing");
        locked(t, p);
        assertFalse(t.resting());
        assertEquals(2.5f, t.spin(2.5f, 1.0f));
        assertFalse(t.layFlat(false));
    }

    private static int kept(ParticlesTweak t, int n) {
        int k = 0;
        for (int i = 0; i < n; i++) if (t.keep()) k++;
        return k;
    }

    @Test void particles_keep_exactly_their_share_and_none_at_zero() {
        ParticlesTweak t = new ParticlesTweak();
        Profile p = new Profile();
        assertEquals(100, kept(t, 100), "off: every particle");
        on(t, p);
        assertEquals(50, kept(t, 100), "50 % by default");
        p.module("particles").setOption("amount", 0);
        TweakSupport.apply(t, p);
        assertEquals(0, kept(t, 1000));
        p.module("particles").setOption("amount", 100);
        TweakSupport.apply(t, p);
        assertEquals(1000, kept(t, 1000));
        p.module("particles").setOption("amount", 30);
        TweakSupport.apply(t, p);
        assertEquals(300, kept(t, 1000), "spread evenly, no random");
        p.module("particles").setOption("amount", 0);
        locked(t, p);
        assertEquals(10, kept(t, 10), "a lock: every particle");
    }

    @Test void time_pins_the_hour_and_keeps_the_day() {
        TimeTweak t = new TimeTweak();
        Profile p = new Profile();
        assertEquals(123_456L, t.dayTime(123_456L));
        on(t, p);
        assertEquals(6_000L, t.dayTime(500L), "noon by default (tick 0 is 6:00)");
        assertEquals(5 * 24_000L + 6_000L, t.dayTime(5 * 24_000L + 23_999L), "the day count (moon phase) stays");
        p.module("time").setOption("hour", 0);
        TweakSupport.apply(t, p);
        assertEquals(18_000L, t.dayTime(0L), "midnight");
        p.module("time").setOption("hour", 6);
        TweakSupport.apply(t, p);
        assertEquals(48_000L, t.dayTime(48_100L));
        p.module("time").setOption("hour", 5);
        TweakSupport.apply(t, p);
        assertEquals(23_000L, t.dayTime(0L));
        assertEquals(-1_000L, t.dayTime(-10L), "negative times count down into the day before");
        locked(t, p);
        assertEquals(777L, t.dayTime(777L));
    }

    @Test void weather_sets_rain_and_thunder_only_while_active() {
        WeatherTweak t = new WeatherTweak();
        Profile p = new Profile();
        assertEquals(0.7f, t.rain(0.7f));
        assertEquals(0.2f, t.thunder(0.2f));
        on(t, p);
        assertEquals(0f, t.rain(0.7f), "clear by default");
        assertEquals(0f, t.thunder(0.2f));
        p.module("weather").setOption("weather", "rain");
        TweakSupport.apply(t, p);
        assertEquals(1f, t.rain(0f));
        assertEquals(0f, t.thunder(0.9f));
        p.module("weather").setOption("weather", "thunder");
        TweakSupport.apply(t, p);
        assertEquals(1f, t.rain(0f));
        assertEquals(1f, t.thunder(0f));
        locked(t, p);
        assertEquals(0.4f, t.rain(0.4f));
        assertEquals(0.1f, t.thunder(0.1f));
    }

    @Test void the_tnt_countdown_shows_seconds_rounded_up_and_its_colour() {
        TntCountdownTweak t = new TntCountdownTweak();
        Profile p = new Profile();
        assertFalse(t.shown());
        on(t, p);
        assertTrue(t.shown());
        assertEquals("4.0", t.label(80));
        assertEquals("4.0", t.label(79));
        assertEquals("3.9", t.label(78));
        assertEquals("0.1", t.label(1));
        assertEquals("0.0", t.label(0));
        assertEquals("0.0", t.label(-5), "below zero counts as zero");
        assertEquals("60.0", t.label(1200));
        assertEquals("60.0+", t.label(1201), "a longer fuse is not cached one by one");
        assertEquals("60.0+", t.label(Integer.MAX_VALUE));
        assertSame(t.label(80), t.label(80), "one string per value");
        assertEquals(0x55FF55, t.colour(80));
        assertEquals(0x55FF55, t.colour(41));
        assertEquals(0xFFFF55, t.colour(40));
        assertEquals(0xFFFF55, t.colour(21));
        assertEquals(0xFF5555, t.colour(20));
        assertEquals(0xFF5555, t.colour(-1));
        locked(t, p);
        assertFalse(t.shown());
    }

    @Test void the_chunk_border_key_asks_for_one_toggle_per_press() {
        ChunkBordersTweak t = new ChunkBordersTweak();
        assertEquals(1, t.keys().size());
        KeySpec key = t.keys().get(0);
        assertEquals("chunk_borders.toggle", key.id());
        assertEquals(KeySpec.Mode.PRESS, key.mode());
        assertEquals(DefaultKey.NONE, key.defaultKey());
        assertEquals("hengst.hint.chunk_borders", t.hintKey());
        Profile p = new Profile();
        t.onKey(0, true, 0L);
        assertFalse(t.takeToggle(false), "off: a press does nothing");
        on(t, p);
        assertFalse(t.takeToggle(false), "the press while off is gone");
        t.onKey(0, true, 0L);
        t.onKey(0, false, 0L);
        assertTrue(t.takeToggle(false));
        assertFalse(t.takeToggle(false), "once per press");
        t.onKey(0, true, 0L);
        assertFalse(t.takeToggle(true), "reduced debug info: the game's own key refuses too");
        assertFalse(t.takeToggle(false), "and the press is dropped");
        t.onKey(0, true, 0L);
        locked(t, p);
        assertFalse(t.takeToggle(false));
    }
}
