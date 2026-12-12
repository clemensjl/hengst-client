package io.github.clemensjl.hengst.mod.common.chat;

import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGate;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.RestrictionPolicy;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Collections;

/** Publishes one feature's state the way the core does; LOCK_ALL is what a server lock from M4 does. */
final class M6Support {
    static final RestrictionPolicy LOCK_ALL = (feature, server) -> true;

    private M6Support() {}

    static void publish(Feature f, Profile p) {
        publish(f, p, RestrictionPolicy.NONE);
    }

    static void publish(Feature f, Profile p, RestrictionPolicy policy) {
        f.onConfigChanged(p.module(f.id()));
        FeatureState.rewrite(Collections.singletonList(f), p, new FeatureGate(GameVersion.V1_8_9, policy));
    }

    /** Several features at once: a rewrite publishes only the features it is given. */
    static void publishAll(Profile p, Feature... fs) {
        for (Feature f : fs) f.onConfigChanged(p.module(f.id()));
        FeatureState.rewrite(java.util.Arrays.asList(fs), p, new FeatureGate(GameVersion.V1_8_9, RestrictionPolicy.NONE));
    }
}
