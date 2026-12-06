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
 * Fullbright (feature 25): the lightmap is built as if the player had night vision of {@code strength} percent (0 to
 * 100, default 100). The adapters pass the game's night vision factor (0 to 1, from the effect or the conduit) through
 * {@link #nightVision}; a stronger game value stays. Only the client's lightmap changes. Allocation free.
 */
public final class FullbrightTweak extends VanillaTweak {
    public static final int NUMBER = 25;
    public static final OptionSpec STRENGTH = OptionSpec.intRange("strength", 100, 0, 100);
    private static final List<OptionSpec> OPTIONS = Collections.singletonList(STRENGTH);

    private float strength = 1f;

    public FullbrightTweak() {
        super("fullbright", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        strength = Math.max(0, Math.min(100, cfg.integer(STRENGTH))) / 100f;
    }

    /** The night vision factor for the lightmap; the game's value while inactive. */
    public float nightVision(float game) {
        return active() ? Math.max(game, strength) : game;
    }
}
