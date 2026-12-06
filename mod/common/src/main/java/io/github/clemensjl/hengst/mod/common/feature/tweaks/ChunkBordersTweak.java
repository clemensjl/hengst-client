package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.DefaultKey;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * Chunk borders (feature 49): an own key (PRESS, unbound by default) switches the chunk borders. 1.21.11 and 26.3
 * switch the game's own debug renderer (as F3+G does); 1.8.9 has none and draws them in the adapter. The adapters ask
 * {@link #takeToggle} once per client tick; like F3+G it refuses while the server reduces debug info. A press while
 * inactive is dropped. Allocation free.
 */
public final class ChunkBordersTweak extends VanillaTweak {
    public static final int NUMBER = 49;
    private static final List<KeySpec> KEYS =
            Collections.singletonList(new KeySpec("chunk_borders.toggle", DefaultKey.NONE, KeySpec.Mode.PRESS));

    private volatile boolean pressed;

    public ChunkBordersTweak() {
        super("chunk_borders", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<KeySpec> keys() {
        return KEYS;
    }

    @Override
    public String hintKey() {
        return "hengst.hint.chunk_borders";
    }

    @Override
    public void onKey(int key, boolean down, long nowNanos) {
        if (down) {
            pressed = true;
        }
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        if (!cfg.enabled()) {
            pressed = false;
        }
    }

    @Override
    public void onGateChanged(boolean active) {
        if (!active) {
            pressed = false;
        }
    }

    /** True once per press while active and debug info is not reduced; the press is used up either way. */
    public boolean takeToggle(boolean reducedDebugInfo) {
        if (!pressed) {
            return false;
        }
        pressed = false;
        return active() && !reducedDebugInfo;
    }
}
