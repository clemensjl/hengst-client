package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Arrays;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * Hit colour (feature 27): the tint a living entity gets while it is hurt, in another colour and strength. The game
 * tints red at 30 %; {@code colour} (default red) and {@code opacity} (0 to 100, default 30) change it, so the defaults
 * are the game's look. Purely visual: the moment and length of the tint stay the game's.
 *
 * <p>Two forms for the two families. 1.8.9 sets the tint as a GL colour per entity: {@link #red()}, {@link #green()},
 * {@link #blue()}, {@link #alpha()}. The modern versions keep it in a small texture that is filled once: its texel
 * {@link #overlayTexel()} is ARGB with the colour and, in alpha, the share of the entity's own colour (the game's value
 * is 0xB2FF0000); the adapter writes it into the texture when the value changes. All queries answer the game's
 * values while {@link #active()} is false. Allocation free.
 */
public final class HitColorTweak extends VanillaTweak {
    public static final int NUMBER = 27;
    public static final OptionSpec COLOUR =
            OptionSpec.choice("colour", "red", "red", "orange", "yellow", "lime", "aqua", "blue", "purple", "white");
    public static final OptionSpec OPACITY = OptionSpec.intRange("opacity", 30, 0, 100);
    private static final List<OptionSpec> OPTIONS = Collections.unmodifiableList(Arrays.asList(COLOUR, OPACITY));
    /** RGB per choice, in the order of {@link #COLOUR}. */
    private static final int[] RGB = {
        0xFF0000, 0xFF8000, 0xFFFF00, 0x00FF00, 0x00FFFF, 0x0000FF, 0x8000FF, 0xFFFFFF
    };
    private static final int GAME_RGB = 0xFF0000;
    private static final float GAME_ALPHA = 0.3f;
    private static final int GAME_TEXEL = texel(GAME_RGB, 30);

    private int rgb = GAME_RGB;
    private float alpha = GAME_ALPHA;
    private int texel = GAME_TEXEL;

    public HitColorTweak() {
        super("hit_color", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        int choice = cfg.choice(COLOUR);
        int opacity = cfg.integer(OPACITY);
        rgb = RGB[choice >= 0 && choice < RGB.length ? choice : 0];
        alpha = opacity / 100f;
        texel = texel(rgb, opacity);
    }

    /** ARGB texel of the modern overlay texture: alpha is the share of the entity's own colour, 255 minus the tint. */
    private static int texel(int rgb, int opacity) {
        int tint = Math.round(255 * opacity / 100f);
        return ((255 - tint) << 24) | rgb;
    }

    public float red() {
        return (activeRgb() >> 16 & 0xFF) / 255f;
    }

    public float green() {
        return (activeRgb() >> 8 & 0xFF) / 255f;
    }

    public float blue() {
        return (activeRgb() & 0xFF) / 255f;
    }

    /** Strength of the tint on 1.8.9, 0 to 1; the game's is 0.3. */
    public float alpha() {
        return active() ? alpha : GAME_ALPHA;
    }

    /** The texel for the modern overlay texture's hurt rows; the game's 0xB2FF0000 while inactive. */
    public int overlayTexel() {
        return active() ? texel : GAME_TEXEL;
    }

    private int activeRgb() {
        return active() ? rgb : GAME_RGB;
    }
}
