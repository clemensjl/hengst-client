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
 * 38: the screen overlays the game draws over the view: the burning-player fire lower or (only with fire resistance)
 * hidden, the carved pumpkin's view mask hidden, the shield held in the hand lower (1.21.11 and 26.3; 1.8.9 has no
 * shield). The fire stays visible without fire resistance: there it is the game's warning of own damage.
 *
 * <p>The offsets are fractions of the overlay's own height: the game draws the fire as unit quads in front of the
 * camera, so 0.1 moves it down by 10 % of that quad, and the shield likewise in its hand space. All queries are
 * allocation free, may be called from the render thread and answer with the game's own behaviour while
 * {@link #active()} is false.
 */
public final class OverlaysTweak extends VanillaTweak {
    public static final int NUMBER = 38;
    /**
     * Measured at FOV 70 (fire pixels in the strip above the hotbar): on 1.21.11 0.1 keeps about a tenth of the fire,
     * 0.2 a sliver, from 0.3 on none; on 1.8.9 at 0.2 the fire lies at the hotbar and is gone in some flame frames.
     * The range ends at 0.15 on every version so the fire stays the game's warning of own damage.
     */
    public static final OptionSpec FIRE_OFFSET = OptionSpec.floatRange("fire_offset", 0.1f, 0f, 0.15f, 0.05f);
    public static final OptionSpec FIRE_HIDDEN = OptionSpec.toggle("fire_hidden", false);
    public static final OptionSpec PUMPKIN_HIDDEN = OptionSpec.toggle("pumpkin_hidden", true);
    /**
     * Measured on 1.21.11 (shield area above the hotbar against offset 0): 0.05 keeps 76 %, 0.1 only 51 %, 0.2 26 %,
     * 0.3 nothing; the range ends at 0.05 so clearly more than half of the shield stays visible. Step 0.01, so the
     * slider has more than two positions.
     */
    public static final OptionSpec SHIELD_OFFSET = OptionSpec.floatRange("shield_offset", 0.05f, 0f, 0.05f, 0.01f);
    private static final List<OptionSpec> OPTIONS =
            Collections.unmodifiableList(Arrays.asList(FIRE_OFFSET, FIRE_HIDDEN, PUMPKIN_HIDDEN, SHIELD_OFFSET));
    private static final List<OptionSpec> OPTIONS_WITHOUT_SHIELD =
            Collections.unmodifiableList(Arrays.asList(FIRE_OFFSET, FIRE_HIDDEN, PUMPKIN_HIDDEN));

    private float fireOffset;
    private boolean fireHidden;
    private boolean pumpkinHidden;
    private float shieldOffset;

    public OverlaysTweak() {
        super("overlays", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    /** 1.8.9 has no shield, so no shield option there (its stored value stays). */
    @Override
    public List<OptionSpec> options(GameVersion v) {
        return v == GameVersion.V1_8_9 ? OPTIONS_WITHOUT_SHIELD : OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        fireOffset = cfg.decimal(FIRE_OFFSET);
        fireHidden = cfg.bool(FIRE_HIDDEN);
        pumpkinHidden = cfg.bool(PUMPKIN_HIDDEN);
        shieldOffset = cfg.decimal(SHIELD_OFFSET);
    }

    /** How far the fire overlay moves down, in units of its own height; 0 while inactive. */
    public float fireOffset() {
        return active() ? fireOffset : 0f;
    }

    /**
     * Whether the adapter skips the fire overlay: only with the option on and only while the player has the fire
     * resistance effect ({@code fireResistant}, read by the adapter from the player). False while inactive.
     */
    public boolean hidesFire(boolean fireResistant) {
        return fireResistant && fireHidden && active();
    }

    /** Whether the adapter skips the carved pumpkin's view mask; false while inactive. */
    public boolean hidesPumpkin() {
        return pumpkinHidden && active();
    }

    /** How far a held shield moves down, in units of the hand's space; 0 while inactive. Not asked on 1.8.9. */
    public float shieldOffset() {
        return active() ? shieldOffset : 0f;
    }
}
