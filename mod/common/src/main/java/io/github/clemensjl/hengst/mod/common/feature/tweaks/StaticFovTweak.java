package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.EnumSet;

/**
 * Static FOV (feature 39): the field of view no longer follows sprinting, speed effects, flying or drawing a bow. The
 * adapters pass the player's FOV modifier (the game's value around 1, from {@code getFieldOfViewModifier} or, on 1.8.9,
 * {@code AbstractClientPlayerEntity.getSpeed}) through {@link #fovModifier}, which answers 1 while active. The modern
 * adapters leave the spyglass alone (its zoom is the item's purpose). No options. Allocation free.
 */
public final class StaticFovTweak extends VanillaTweak {
    public static final int NUMBER = 39;

    public StaticFovTweak() {
        super("static_fov", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    public float fovModifier(float gameModifier) {
        return active() ? 1.0f : gameModifier;
    }
}
