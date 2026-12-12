package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.DefaultKey;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Arrays;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * Zoom (feature 23): while its key is held (HOLD, unbound by default) the world's field of view is divided by
 * {@code factor} (2 to 10, default 4) and, with {@code slow_mouse} (on), the mouse turns slower by the same factor.
 * The hand keeps its field of view. The adapters pass the game's world FOV through {@link #fov} and scale the mouse
 * deltas by {@link #mouseScale}; both are the game's values while the key is up or the feature inactive. A lock or a
 * switch-off drops the held key. Allocation free.
 */
public final class ZoomTweak extends VanillaTweak {
    public static final int NUMBER = 23;
    public static final OptionSpec FACTOR = OptionSpec.intRange("factor", 4, 2, 10);
    public static final OptionSpec SLOW_MOUSE = OptionSpec.toggle("slow_mouse", true);
    private static final List<OptionSpec> OPTIONS = Collections.unmodifiableList(Arrays.asList(FACTOR, SLOW_MOUSE));
    private static final List<KeySpec> KEYS =
            Collections.singletonList(new KeySpec("zoom.hold", DefaultKey.NONE, KeySpec.Mode.HOLD));

    private volatile boolean held;
    private float factor = 4f;
    private boolean slowMouse = true;

    public ZoomTweak() {
        super("zoom", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public List<KeySpec> keys() {
        return KEYS;
    }

    @Override
    public String hintKey() {
        return "hengst.hint.zoom";
    }

    @Override
    public void onKey(int key, boolean down, long nowNanos) {
        held = down;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        factor = Math.max(2, Math.min(10, cfg.integer(FACTOR)));
        slowMouse = cfg.bool(SLOW_MOUSE);
        if (!cfg.enabled()) {
            held = false;
        }
    }

    @Override
    public void onGateChanged(boolean active) {
        if (!active) {
            held = false;
        }
    }

    /** Zooming now: active and the key held. */
    public boolean zooming() {
        return held && active();
    }

    /** The world's field of view in degrees; the game's value unless zooming. */
    public float fov(float gameFov) {
        return zooming() ? gameFov / factor : gameFov;
    }

    /** Factor for the mouse deltas: 1 unless zooming with {@code slow_mouse}. */
    public double mouseScale() {
        return zooming() && slowMouse ? 1.0 / factor : 1.0;
    }
}
