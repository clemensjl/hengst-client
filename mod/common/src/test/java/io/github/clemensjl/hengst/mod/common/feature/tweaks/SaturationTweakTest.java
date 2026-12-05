package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.hud.SaturationText;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import java.nio.file.Paths;
import java.util.Arrays;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;

class SaturationTweakTest {
    private final SaturationTweak tweak = new SaturationTweak();
    private final Profile profile = new Profile();
    private final FakePlatform game = new FakePlatform(Paths.get("unused"));
    private final FakeCanvas canvas = new FakeCanvas();

    @BeforeEach void setUp() {
        game.inWorld = true;
        game.foodLevel = 18;
        game.saturation = 5.4f;
        TweakSupport.entry(profile, tweak);
        TweakSupport.apply(tweak, profile);
    }

    @Test void identity_and_versions() {
        assertEquals("saturation", tweak.id());
        assertEquals(20, tweak.number());
        assertEquals(FeatureGroup.HUD, tweak.group());
        for (GameVersion v : GameVersion.values()) assertTrue(tweak.supports(v), v.id());
    }

    @Test void saturation_text_once_per_change() {
        SaturationText text = new SaturationText();
        assertNull(text.text());
        String a = text.update(5.4f);
        assertEquals("5.4", a);
        assertEquals(1, text.builds());
        assertSame(a, text.update(5.4f));
        assertSame(a, text.update(5.41f));                              // the shown tenth did not change
        assertEquals(1, text.builds());
        assertEquals("5.5", text.update(5.46f));
        assertEquals("20.0", text.update(20f));
        assertEquals("0.0", text.update(0f));
        assertEquals("0.0", text.update(-3f));                          // never negative
        assertEquals(4, text.builds());
    }

    @Test void text_style_draws_the_number_right_of_the_hunger_bar() {
        tweak.tick(game);
        tweak.render(canvas, game);
        // hunger bar ends at width/2 + 91 = 251, icons at height - 39 = 201
        assertEquals(Arrays.asList("text 5.4 253 202 ffffaa00 true"), canvas.calls);
    }

    @Test void bar_style_draws_a_thin_bar_above_the_hunger_bar_from_its_right_end() {
        profile.module("saturation").setOption("style", "bar");
        TweakSupport.apply(tweak, profile);
        tweak.tick(game);
        tweak.render(canvas, game);
        // 5.4 points at 4 px each: 22 px, ending at the bar's right end, in the free row above the icons
        assertEquals(Arrays.asList("fill 229 200 251 201 ffffaa00"), canvas.calls);
        game.saturation = 0f;
        tweak.tick(game);
        canvas.calls.clear();
        tweak.render(canvas, game);
        assertTrue(canvas.calls.isEmpty());
    }

    @Test void saturation_hidden_with_vehicle_health() {
        tweak.tick(game);
        game.vehicleHealthShown = true;
        tweak.render(canvas, game);
        assertTrue(canvas.calls.isEmpty());
    }

    @Test void nothing_is_drawn_where_the_game_draws_no_hunger_bar() {
        tweak.tick(game);
        game.foodLevel = -1;                                            // creative, spectator, no player
        tweak.render(canvas, game);
        game.foodLevel = 18;
        game.hudHidden = true;
        tweak.render(canvas, game);
        game.hudHidden = false;
        game.inWorld = false;
        tweak.render(canvas, game);
        assertTrue(canvas.calls.isEmpty());
    }

    @Test void a_lock_switches_it_off_without_a_special_case() {
        TweakSupport.apply(tweak, profile, GameVersion.V1_8_9, TweakSupport.LOCK_ALL);
        assertFalse(tweak.active());
    }
}
