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
 * Particles (feature 32): only damps or switches off. {@code amount} (0 to 100 percent, default 50) is the share of new
 * particles the game keeps; the adapters ask {@link #keep} once per particle the game adds and drop it on false. The
 * share is spread evenly by a counter, without randomness, so 30 percent keeps exactly 3 of every 10. Client thread
 * only. Allocation free.
 */
public final class ParticlesTweak extends VanillaTweak {
    public static final int NUMBER = 32;
    public static final OptionSpec AMOUNT = OptionSpec.intRange("amount", 50, 0, 100);
    private static final List<OptionSpec> OPTIONS = Collections.singletonList(AMOUNT);

    private int amount = 50;
    private int counter;

    public ParticlesTweak() {
        super("particles", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        amount = Math.max(0, Math.min(100, cfg.integer(AMOUNT)));
        counter = 0;
    }

    /** Whether the next new particle is kept; always while inactive. */
    public boolean keep() {
        if (!active()) {
            return true;
        }
        counter += amount;
        if (counter >= 100) {
            counter -= 100;
            return true;
        }
        return false;
    }
}
