package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGate;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.RestrictionPolicy;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Collections;

/** Applies a profile entry to one tweak the way the core does: options first, then the published feature state. */
final class TweakSupport {
    /** Blocks every feature on every server and in single player: what a lock from M4 does to a listed feature. */
    static final RestrictionPolicy LOCK_ALL = new RestrictionPolicy() {
        @Override
        public boolean restricted(Feature feature, String server) {
            return true;
        }
    };

    private TweakSupport() {}

    /** The tweak's entry in a fresh profile, switched on; set options on it, then call {@link #apply}. */
    static ModuleConfig entry(Profile p, VanillaTweak t) {
        ModuleConfig c = p.module(t.id());
        c.setEnabled(true);
        return c;
    }

    static void apply(VanillaTweak t, Profile p, GameVersion v, RestrictionPolicy policy) {
        t.onConfigChanged(p.module(t.id()));
        FeatureState.rewrite(Collections.<Feature>singletonList(t), p, new FeatureGate(v, policy));
    }

    static void apply(VanillaTweak t, Profile p) {
        apply(t, p, GameVersion.V1_8_9, RestrictionPolicy.NONE);
    }
}
