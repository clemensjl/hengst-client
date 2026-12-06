package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * Enchantment glint colour (feature 40). Two ways the game tints the glint, both answered here:
 * <ul>
 * <li>1.8.9 draws a grey texture with the tint {@link #GAME_RGB} (item) or a dimmed copy of it (armour):
 * {@link #rgb} replaces the item tint, {@link #factor} scales the armour tint per channel.</li>
 * <li>1.21.11 bakes the purple into the texture and draws it with a white colour modulator: {@link #factor} is the
 * modulator that turns the purple into the chosen colour.</li>
 * </ul>
 * 26.3 draws the glint in the item and entity shaders without any colour input, so the feature is not offered there.
 * Allocation free.
 */
public final class GlintColorTweak extends VanillaTweak {
    public static final int NUMBER = 40;
    /** The game's glint tint on 1.8.9 (the item constant -8372020 without alpha); the texture's hue on 1.21.11. */
    public static final int GAME_RGB = 0x8040CC;
    public static final OptionSpec COLOUR = OptionSpec.choice("colour", "aqua",
            "white", "red", "orange", "yellow", "lime", "aqua", "blue", "purple", "pink");
    private static final List<OptionSpec> OPTIONS = Collections.singletonList(COLOUR);
    /** RGB per choice, in the order of {@link #COLOUR}; purple is the game's own. */
    private static final int[] RGB = {0xFFFFFF, 0xE02020, 0xE08020, 0xE0E020, 0x40E020, 0x20C0E0, 0x2040E0, GAME_RGB,
            0xE040A0};

    private int rgb = GAME_RGB;
    private final float[] factor = {1f, 1f, 1f};

    public GlintColorTweak() {
        super("glint_color", NUMBER, FeatureGroup.VISUAL, EnumSet.of(GameVersion.V1_8_9, GameVersion.V1_21_11));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        rgb = RGB[cfg.choice(COLOUR)];
        for (int c = 0; c < 3; c++) {
            int shift = 16 - 8 * c;
            factor[c] = ((rgb >> shift) & 0xFF) / (float) ((GAME_RGB >> shift) & 0xFF);
        }
    }

    /** The glint tint for the game's tint passed in (RGB, no alpha). */
    public int rgb(int gameRgb) {
        return active() ? rgb : gameRgb;
    }

    /** The factor on the game's channel {@code c} (0 red, 1 green, 2 blue); 1 while inactive. */
    public float factor(int c) {
        return active() ? factor[c] : 1f;
    }
}
