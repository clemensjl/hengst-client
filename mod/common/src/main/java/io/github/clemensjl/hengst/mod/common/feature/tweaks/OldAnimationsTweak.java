package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Arrays;
import java.util.EnumSet;
import java.util.List;

/**
 * Old animations (feature 30, 1.8.9 only). One animation of 1.7 that PvP players miss: {@code block_hit} (on) lets the
 * sword swing while it is blocked; 1.8 holds the blocking sword still. Purely the first-person view of the own hand:
 * the attack itself is unchanged. The modern versions have no sword blocking, so the feature does not exist there.
 * Further 1.7 animations (bow, rod, eating, armour damage colour) are not part of it. Allocation free.
 */
public final class OldAnimationsTweak extends VanillaTweak {
    public static final int NUMBER = 30;
    public static final OptionSpec BLOCK_HIT = OptionSpec.toggle("block_hit", true);
    private static final List<OptionSpec> OPTIONS = Arrays.asList(BLOCK_HIT);

    private boolean blockHit;

    public OldAnimationsTweak() {
        super("old_animations", NUMBER, FeatureGroup.VISUAL, EnumSet.of(GameVersion.V1_8_9));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        blockHit = cfg.bool(BLOCK_HIT);
    }

    /** Whether the adapter lets the blocking sword swing (1.7 block hitting); false while inactive. */
    public boolean swingWhileBlocking() {
        return active() && blockHit;
    }
}
