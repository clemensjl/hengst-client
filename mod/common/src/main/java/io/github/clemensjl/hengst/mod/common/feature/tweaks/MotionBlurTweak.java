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
 * Motion blur (feature 28): every frame is mixed with the previous mixed frame. {@code strength} picks one of
 * {@link #LEVELS} fixed shares of the previous frame; the modern adapters ship one post effect per level (their
 * uniforms are static), 1.8.9 blends with that share directly. The trail is frame rate dependent: the same share
 * fades faster in time at a low frame rate. Off by default and not part of the default selection (spec 8.8), because it
 * costs a full screen pass per frame. Allocation free.
 */
public final class MotionBlurTweak extends VanillaTweak {
    public static final int NUMBER = 28;
    public static final int LEVELS = 3;
    public static final OptionSpec STRENGTH = OptionSpec.choice("strength", "medium", "low", "medium", "high");
    private static final List<OptionSpec> OPTIONS = Collections.singletonList(STRENGTH);
    private static final float[] BLEND = {0.5f, 0.7f, 0.85f};

    private int level = 1;

    public MotionBlurTweak() {
        super("motion_blur", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        level = cfg.choice(STRENGTH);
    }

    /** The share of the previous frame at a level, 0 to {@link #LEVELS} - 1. */
    public static float blendOf(int level) {
        return BLEND[level];
    }

    /** The level to draw, or -1 for no effect. */
    public int level() {
        return active() ? level : -1;
    }

    /** The share of the previous frame, 0 for no effect. */
    public float blend() {
        return active() ? BLEND[level] : 0f;
    }
}
