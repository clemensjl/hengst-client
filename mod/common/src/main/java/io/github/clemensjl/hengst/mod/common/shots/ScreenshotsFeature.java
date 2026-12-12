package io.github.clemensjl.hengst.mod.common.shots;

import io.github.clemensjl.hengst.mod.common.feature.DefaultKey;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * Screenshot manager (feature 43): a key opens {@link GalleryScreen} over the game's own screenshot folder. The game
 * takes the screenshots as always; the mod only reads and shows them. Client thread.
 */
public final class ScreenshotsFeature extends Feature {
    public static final int NUMBER = 43;
    private static final List<KeySpec> KEYS = Collections.singletonList(
            new KeySpec("screenshots.open", DefaultKey.NONE, KeySpec.Mode.PRESS));

    private Runnable opener;

    public ScreenshotsFeature() {
        super("screenshots", NUMBER, FeatureGroup.COMFORT, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<KeySpec> keys() {
        return KEYS;
    }

    @Override
    public String hintKey() {
        return "hengst.hint.screenshots";
    }

    /** What the key does (the core opens the gallery). */
    public void setOpener(Runnable opener) {
        this.opener = opener;
    }

    @Override
    public void onKey(int key, boolean down, long nowNanos) {
        if (down && key == 0 && opener != null && FeatureState.on(NUMBER)) {
            opener.run();
        }
    }
}
