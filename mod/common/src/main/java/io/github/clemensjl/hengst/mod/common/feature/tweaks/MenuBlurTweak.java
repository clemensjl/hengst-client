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
 * Menu blur and GUI scale (feature 48): quick access to two display values. While active the mod's values replace the
 * game's own options when the game reads them; the game's options file stays unchanged, and switching the feature off
 * gives the game's values back. {@code blur} uses the game's range 0 to 10 (default 5, the game's default); 1.8.9 has
 * no menu blur of its own, the adapter draws one behind screens while a world is open. {@code gui_scale} "game" keeps
 * the game's scale, "auto" is the game's 0, then 1 to 6 (the game caps a value above the window's maximum).
 * Allocation free.
 */
public final class MenuBlurTweak extends VanillaTweak {
    public static final int NUMBER = 48;
    public static final int MAX_BLUR = 10;
    public static final OptionSpec BLUR = OptionSpec.intRange("blur", 5, 0, MAX_BLUR);
    public static final OptionSpec GUI_SCALE = OptionSpec.choice("gui_scale", "game",
            "game", "auto", "1", "2", "3", "4", "5", "6");
    private static final List<OptionSpec> OPTIONS = Collections.unmodifiableList(Arrays.asList(BLUR, GUI_SCALE));

    private int blur = 5;
    /** The game's GUI scale number, or -1 for the game's own value. */
    private int scale = -1;

    public MenuBlurTweak() {
        super("menu_blur", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        blur = Math.max(0, Math.min(MAX_BLUR, cfg.integer(BLUR)));
        scale = cfg.choice(GUI_SCALE) - 1;
    }

    /** The menu blur radius for the game's value passed in. */
    public int blur(int gameBlur) {
        return active() ? blur : gameBlur;
    }

    /** The GUI scale option (0 auto) for the game's value passed in. */
    public int guiScale(int gameScale) {
        return active() && scale >= 0 ? scale : gameScale;
    }
}
