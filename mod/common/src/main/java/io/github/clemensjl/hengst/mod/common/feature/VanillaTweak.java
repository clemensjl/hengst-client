package io.github.clemensjl.hengst.mod.common.feature;

import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import java.util.EnumSet;

/**
 * A feature that changes an element the game draws itself (scoreboard, boss bar, crosshair, ...) instead of adding a
 * movable HUD module: options, no layout, no style rows. Subclasses copy their options into primitive fields in
 * {@link #onConfigChanged} and answer the adapters' hooks from them.
 *
 * <p>Every query a subclass offers to the adapters starts with {@link #active()} and answers with the game's own
 * behaviour (scale 1, offset 0, nothing hidden, the colour passed in) while it is false. A feature that is switched
 * off, unsupported on this version or restricted on this server (a server lock, spec 9) therefore needs no code of
 * its own: the lock flips {@link FeatureState} and every hook falls back to vanilla.
 */
public abstract class VanillaTweak extends Feature {
    protected VanillaTweak(String id, int number, FeatureGroup group, EnumSet<GameVersion> versions) {
        super(id, number, group, versions);
    }

    /** Switched on, supported here and not restricted: one volatile read, no allocation, any thread. */
    public final boolean active() {
        return FeatureState.on(number());
    }

    /**
     * The core calls this at the end of every client tick while {@link #active()} is true. The default does nothing.
     * Must not allocate unless a shown value changed.
     */
    public void tick(GameView game) {}
}
