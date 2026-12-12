package io.github.clemensjl.hengst.mod.common.chat;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * Nametag options (feature 35): the player's own nametag in third person (F5), which the game never draws for the
 * camera entity. Only the player's own display changes. The adapters ask {@link #showOwn} in the game's "should this
 * entity show its name" check for the local player only. Allocation free.
 */
public final class NametagTweak extends VanillaTweak {
    public static final int NUMBER = 35;
    static final OptionSpec OWN = OptionSpec.toggle("own", true);
    private static final List<OptionSpec> OPTIONS = Collections.singletonList(OWN);

    private boolean own = true;

    public NametagTweak() {
        super("nametags", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        own = cfg.bool(OWN);
    }

    /** Whether the own nametag is drawn in third person. */
    public boolean showOwn() {
        return active() && own;
    }
}
