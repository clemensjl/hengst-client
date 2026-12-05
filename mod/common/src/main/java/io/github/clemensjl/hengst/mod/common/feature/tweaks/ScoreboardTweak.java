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
 * 17: the game's sidebar scoreboard, scaled about its anchor (right edge, middle of the screen), moved down by
 * {@code offset_y}, with the score column hidden and the background opacity changed on request. The game still draws
 * the sidebar; the adapter wraps that drawing in {@link #translateX}, {@link #translateY} and {@link #scale}, skips the
 * score text while {@link #hidesNumbers} and passes the game's background colours through {@link #background}.
 * All queries are allocation free and answer with the game's own values while {@link #active()} is false.
 */
public final class ScoreboardTweak extends VanillaTweak {
    public static final int NUMBER = 17;
    public static final OptionSpec SCALE = OptionSpec.floatRange("scale", 1.0f, 0.5f, 1.5f, 0.05f);
    public static final OptionSpec OFFSET_Y = OptionSpec.intRange("offset_y", 0, -100, 100);
    public static final OptionSpec HIDE_NUMBERS = OptionSpec.toggle("hide_numbers", false);
    /**
     * Opacity of the line backgrounds in percent. The default 30 is the game's own (modern: 30 % for the lines, 40 % for
     * the title; 1.8.9: alpha 0x50 and 0x60): every other value scales the game's alpha by {@code value / 30}, so the
     * title stays a little darker than the lines and 0 makes both transparent.
     */
    public static final OptionSpec BACKGROUND = OptionSpec.intRange("background", 30, 0, 100);
    private static final int VANILLA_BACKGROUND = 30;
    private static final List<OptionSpec> OPTIONS =
            Collections.unmodifiableList(Arrays.asList(SCALE, OFFSET_Y, HIDE_NUMBERS, BACKGROUND));

    private float scale = 1.0f;
    private int offsetY;
    private boolean hideNumbers;
    private int background = VANILLA_BACKGROUND;

    public ScoreboardTweak() {
        super("scoreboard", NUMBER, FeatureGroup.HUD, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        scale = cfg.decimal(SCALE);
        offsetY = cfg.integer(OFFSET_Y);
        hideNumbers = cfg.bool(HIDE_NUMBERS);
        background = cfg.integer(BACKGROUND);
    }

    /** Scale of the whole sidebar; 1 while inactive. */
    public float scale() {
        return active() ? scale : 1.0f;
    }

    /** GUI pixels the sidebar moves down (negative: up); 0 while inactive. */
    public int offsetY() {
        return active() ? offsetY : 0;
    }

    /** Whether the adapter leaves out the score column (the red numbers); false while inactive. */
    public boolean hidesNumbers() {
        return active() && hideNumbers;
    }

    /**
     * The colour to draw for a background the game would draw in {@code vanillaArgb}: same colour, alpha scaled by the
     * option (clamped to opaque). The game's colour unchanged while inactive or at the default.
     */
    public int background(int vanillaArgb) {
        if (!active() || background == VANILLA_BACKGROUND) {
            return vanillaArgb;
        }
        int alpha = Math.min(255, (vanillaArgb >>> 24) * background / VANILLA_BACKGROUND);
        return (alpha << 24) | (vanillaArgb & 0x00FFFFFF);
    }

    /**
     * Horizontal translation of the transform {@code x' = translateX + scale * x}: the right edge of the screen stays in
     * place. 0 while inactive.
     */
    public float translateX(int screenWidth) {
        return active() ? screenWidth * (1.0f - scale) : 0f;
    }

    /**
     * Vertical translation of the transform {@code y' = translateY + scale * y}: the middle of the screen stays in place,
     * then the offset is added. 0 while inactive.
     */
    public float translateY(int screenHeight) {
        return active() ? screenHeight / 2.0f * (1.0f - scale) + offsetY : 0f;
    }
}
