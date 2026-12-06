package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.EnumSet;

/**
 * Item physics (feature 31): dropped items rest on the ground instead of bobbing and spinning. Each item keeps a fixed
 * angle of its own (the adapters pass the item's random bob offset, the game's per-item seed, as {@code rest}); flat
 * items (no depth in their model) lie down, blocks keep standing. Only the drawing changes, not the item's position.
 * No options. Allocation free.
 */
public final class ItemPhysicsTweak extends VanillaTweak {
    public static final int NUMBER = 31;

    public ItemPhysicsTweak() {
        super("item_physics", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    /** No bob: the adapters draw the item at the bottom of its bob, where it touches the ground. */
    public boolean resting() {
        return active();
    }

    /** The item's turn (in the game's unit): its fixed {@code rest} angle while active, otherwise the game's spin. */
    public float spin(float game, float rest) {
        return active() ? rest : game;
    }

    /** Whether the item is turned to lie on the ground: only a flat item, only while active. */
    public boolean layFlat(boolean hasDepth) {
        return active() && !hasDepth;
    }
}
