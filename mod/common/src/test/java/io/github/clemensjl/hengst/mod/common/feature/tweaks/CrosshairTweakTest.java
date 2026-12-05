package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.hud.CrosshairModel;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import java.nio.file.Paths;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;

class CrosshairTweakTest {
    private final CrosshairTweak tweak = new CrosshairTweak();
    private final Profile profile = new Profile();
    private final FakePlatform game = new FakePlatform(Paths.get("unused"));
    private final FakeCanvas canvas = new FakeCanvas();
    private ModuleConfig cfg;

    @BeforeEach void setUp() {
        game.inWorld = true;
        cfg = TweakSupport.entry(profile, tweak);
        TweakSupport.apply(tweak, profile);
    }

    @Test void identity_and_versions() {
        assertEquals("crosshair", tweak.id());
        assertEquals(26, tweak.number());
        assertEquals(FeatureGroup.HUD, tweak.group());
        for (GameVersion v : GameVersion.values()) assertTrue(tweak.supports(v), v.id());
    }

    @Test void the_defaults_are_a_white_outlined_cross_with_a_small_gap() {
        // cross, length 4, thickness 1, gap 1, outline: four arms, each with its outline
        assertEquals(8, tweak.model().count());
        tweak.render(canvas, game);
        // centre pixel of a 320 x 240 screen as the game centres its crosshair: (319 / 2, 239 / 2)
        assertTrue(canvas.calls.contains("fill 161 119 165 120 ffffffff"), canvas.calls.toString());
        assertTrue(canvas.calls.contains("fill 160 118 166 121 ff000000"), canvas.calls.toString());
    }

    @Test void options_shape_the_model_and_the_colour_comes_from_the_palette() {
        cfg.setOption("shape", "dot");
        cfg.setOption("thickness", 3);
        cfg.setOption("outline", false);
        cfg.setOption("colour", "red");
        TweakSupport.apply(tweak, profile);
        tweak.render(canvas, game);
        assertEquals(java.util.Arrays.asList("fill 158 118 161 121 ffff5555"), canvas.calls);
    }

    @Test void unchanged_options_do_not_rebuild_the_model() {
        int rebuilds = tweak.model().rebuilds();
        TweakSupport.apply(tweak, profile);
        TweakSupport.apply(tweak, profile);
        assertEquals(rebuilds, tweak.model().rebuilds());
        cfg.setOption("gap", 5);
        TweakSupport.apply(tweak, profile);
        assertEquals(rebuilds + 1, tweak.model().rebuilds());
    }

    @Test void nothing_is_drawn_under_f1_with_a_screen_open_or_outside_a_world() {
        game.hudHidden = true;
        tweak.render(canvas, game);
        game.hudHidden = false;
        game.screenOpen = true;
        tweak.render(canvas, game);
        game.screenOpen = false;
        game.inWorld = false;
        tweak.render(canvas, game);
        assertTrue(canvas.calls.isEmpty());
    }

    @Test void the_palette_matches_the_shape_constants_and_option_order() {
        assertEquals(CrosshairModel.CROSS, cfg.choice(CrosshairTweak.SHAPE));
        assertEquals(java.util.Arrays.asList("cross", "dot", "cross_dot", "circle"), java.util.Arrays.asList(CrosshairTweak.SHAPE.values()));
        assertEquals(CrosshairTweak.COLOUR.values().length, CrosshairTweak.COLOURS.length);
    }

    @Test void a_lock_switches_it_off_without_a_special_case() {
        TweakSupport.apply(tweak, profile, GameVersion.V26_3, TweakSupport.LOCK_ALL);
        assertFalse(tweak.active());
    }
}
