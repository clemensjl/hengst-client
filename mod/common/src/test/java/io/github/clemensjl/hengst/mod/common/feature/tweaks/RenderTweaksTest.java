package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.RestrictionPolicy;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import org.junit.jupiter.api.Test;

/**
 * M7: motion blur (28), glint colour (40), menu blur and GUI scale (48). Every query answers the game's value while
 * inactive (off, unsupported or locked).
 */
class RenderTweaksTest {
    private static void on(VanillaTweak t, Profile p) {
        TweakSupport.entry(p, t);
        TweakSupport.apply(t, p);
    }

    private static void locked(VanillaTweak t, Profile p) {
        TweakSupport.apply(t, p, GameVersion.V1_21_11, TweakSupport.LOCK_ALL);
    }

    @Test void the_ids_numbers_and_versions() {
        VanillaTweak[] all = {new MotionBlurTweak(), new GlintColorTweak(), new MenuBlurTweak()};
        String[] ids = {"motion_blur", "glint_color", "menu_blur"};
        int[] numbers = {28, 40, 48};
        for (int i = 0; i < all.length; i++) {
            assertEquals(ids[i], all[i].id());
            assertEquals(numbers[i], all[i].number());
        }
        for (GameVersion v : GameVersion.values()) {
            assertTrue(all[0].supports(v), "motion blur on " + v.id());
            assertTrue(all[2].supports(v), "menu blur on " + v.id());
        }
        assertTrue(all[1].supports(GameVersion.V1_8_9));
        assertTrue(all[1].supports(GameVersion.V1_21_11));
        assertFalse(all[1].supports(GameVersion.V26_3), "26.3 draws the glint without a colour (spec 7.10)");
    }

    @Test void motion_blur_picks_a_level_and_its_share_of_the_last_frame() {
        MotionBlurTweak t = new MotionBlurTweak();
        Profile p = new Profile();
        TweakSupport.apply(t, p); // off in a fresh profile; the feature state is shared between tests
        assertEquals(-1, t.level(), "inactive: no effect");
        assertEquals(0f, t.blend());
        on(t, p);
        assertEquals(1, t.level(), "medium by default");
        assertEquals(0.7f, t.blend(), 1e-6f);
        p.module("motion_blur").setOption("strength", "low");
        TweakSupport.apply(t, p);
        assertEquals(0, t.level());
        assertEquals(0.5f, t.blend(), 1e-6f);
        p.module("motion_blur").setOption("strength", "high");
        TweakSupport.apply(t, p);
        assertEquals(2, t.level());
        assertEquals(0.85f, t.blend(), 1e-6f);
        p.module("motion_blur").setOption("strength", "bogus");
        TweakSupport.apply(t, p);
        assertEquals(1, t.level(), "an unknown value is the default");
        locked(t, p);
        assertEquals(-1, t.level());
        assertEquals(0f, t.blend());
    }

    @Test void every_level_has_a_share_below_one() {
        for (int level = 0; level < MotionBlurTweak.LEVELS; level++) {
            float b = MotionBlurTweak.blendOf(level);
            assertTrue(b > 0f && b < 1f, "level " + level + ": " + b);
        }
    }

    @Test void glint_colour_replaces_the_game_tint() {
        GlintColorTweak t = new GlintColorTweak();
        Profile p = new Profile();
        TweakSupport.apply(t, p);
        assertEquals(GlintColorTweak.GAME_RGB, t.rgb(GlintColorTweak.GAME_RGB), "inactive: the game's tint");
        for (int c = 0; c < 3; c++) assertEquals(1f, t.factor(c), "inactive: no change of the texture");
        on(t, p);
        assertEquals(0x20C0E0, t.rgb(GlintColorTweak.GAME_RGB), "aqua by default");
        p.module("glint_color").setOption("colour", "purple");
        TweakSupport.apply(t, p);
        assertEquals(GlintColorTweak.GAME_RGB, t.rgb(0), "purple is the game's own tint");
        for (int c = 0; c < 3; c++) assertEquals(1f, t.factor(c), 1e-6f, "purple keeps a purple texture as it is");
        p.module("glint_color").setOption("colour", "red");
        TweakSupport.apply(t, p);
        assertEquals(0xE02020, t.rgb(GlintColorTweak.GAME_RGB));
        assertEquals(0xE0 / (float) 0x80, t.factor(0), 1e-6f, "red over the game's red");
        assertEquals(0x20 / (float) 0x40, t.factor(1), 1e-6f);
        assertEquals(0x20 / (float) 0xCC, t.factor(2), 1e-6f);
        locked(t, p);
        assertEquals(0x123456, t.rgb(0x123456));
        assertEquals(1f, t.factor(0));
    }

    @Test void glint_colour_does_nothing_on_26_3() {
        GlintColorTweak t = new GlintColorTweak();
        Profile p = new Profile();
        TweakSupport.entry(p, t).setOption("colour", "red");
        TweakSupport.apply(t, p, GameVersion.V26_3, RestrictionPolicy.NONE);
        assertFalse(t.active());
        assertEquals(GlintColorTweak.GAME_RGB, t.rgb(GlintColorTweak.GAME_RGB));
    }

    @Test void menu_blur_and_gui_scale_replace_the_game_values_while_on() {
        MenuBlurTweak t = new MenuBlurTweak();
        Profile p = new Profile();
        TweakSupport.apply(t, p);
        assertEquals(7, t.blur(7), "inactive: the game's blur");
        assertEquals(3, t.guiScale(3), "inactive: the game's scale");
        on(t, p);
        assertEquals(5, t.blur(7), "5 by default, the game's own default");
        assertEquals(3, t.guiScale(3), "the scale stays the game's by default");
        p.module("menu_blur").setOption("blur", 0);
        p.module("menu_blur").setOption("gui_scale", "auto");
        TweakSupport.apply(t, p);
        assertEquals(0, t.blur(7), "0: no blur");
        assertEquals(0, t.guiScale(3), "auto is the game's 0");
        p.module("menu_blur").setOption("gui_scale", "4");
        p.module("menu_blur").setOption("blur", 99);
        TweakSupport.apply(t, p);
        assertEquals(4, t.guiScale(2));
        assertEquals(10, t.blur(2), "clamped to the game's range");
        locked(t, p);
        assertEquals(2, t.guiScale(2));
        assertEquals(2, t.blur(2));
    }

    @Test void every_gui_scale_choice_maps_to_the_game_number() {
        MenuBlurTweak t = new MenuBlurTweak();
        Profile p = new Profile();
        on(t, p);
        String[] values = {"auto", "1", "2", "3", "4", "5", "6"};
        for (int i = 0; i < values.length; i++) {
            p.module("menu_blur").setOption("gui_scale", values[i]);
            TweakSupport.apply(t, p);
            assertEquals(i, t.guiScale(9), values[i]);
        }
        locked(t, p);
    }
}
