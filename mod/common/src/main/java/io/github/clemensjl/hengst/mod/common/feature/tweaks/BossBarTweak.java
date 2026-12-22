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
 * 18: the game's boss bars, scaled about their anchor (top centre), moved down by {@code offset_y} or hidden. The game
 * still draws them; the adapter skips the drawing while {@link #hidden()} and otherwise wraps it in
 * {@link #translateX}, {@link #translateY} and {@link #scale}. All queries are allocation free and answer with the
 * game's own values while {@link #active()} is false.
 */
public final class BossBarTweak extends VanillaTweak {
    public static final int NUMBER = 18;
    public static final OptionSpec SCALE = OptionSpec.floatRange("scale", 1.0f, 0.5f, 1.5f, 0.05f);
    public static final OptionSpec HIDDEN = OptionSpec.toggle("hidden", false);
    public static final OptionSpec OFFSET_Y = OptionSpec.intRange("offset_y", 0, 0, 100);
    private static final List<OptionSpec> OPTIONS = Collections.unmodifiableList(Arrays.asList(SCALE, HIDDEN, OFFSET_Y));

    private float scale = 1.0f;
    private boolean hidden;
    private int offsetY;

    public BossBarTweak() {
        super("boss_bar", NUMBER, FeatureGroup.HUD, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        scale = cfg.decimal(SCALE);
        hidden = cfg.bool(HIDDEN);
        offsetY = cfg.integer(OFFSET_Y);
    }

    /** Scale of all boss bars; 1 while inactive. */
    public float scale() {
        return active() ? scale : 1.0f;
    }

    /** GUI pixels the bars move down; 0 while inactive. */
    public int offsetY() {
        return active() ? offsetY : 0;
    }

    /** Whether the adapter skips the boss bars; false while inactive. */
    public boolean hidden() {
        return active() && hidden;
    }

    /** Horizontal translation of {@code x' = translateX + scale * x}: the centre of the screen stays. 0 while inactive. */
    public float translateX(int screenWidth) {
        return active() ? screenWidth / 2.0f * (1.0f - scale) : 0f;
    }

    /** Vertical translation of {@code y' = translateY + scale * y}: the top edge stays, then the offset. 0 while inactive. */
    public float translateY() {
        return active() ? offsetY : 0f;
    }
}
