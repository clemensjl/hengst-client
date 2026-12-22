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
 * Block outline (feature 29): colour and opacity of the outline around the block the player looks at. {@code colour}
 * ("game" keeps the game's colour) and {@code opacity} (10 to 100 percent, default 40, the game's own) replace the
 * outline's ARGB; the defaults give the game's outline. The adapters pass the game's colour through {@link #color}. Only
 * the main outline line changes (the high-contrast option's dark backing line stays). Allocation free.
 */
public final class BlockOutlineTweak extends VanillaTweak {
    public static final int NUMBER = 29;
    public static final OptionSpec COLOUR = OptionSpec.choice("colour", "game",
            "game", "white", "red", "orange", "yellow", "lime", "aqua", "blue", "purple");
    public static final OptionSpec OPACITY = OptionSpec.intRange("opacity", 40, 10, 100);
    private static final List<OptionSpec> OPTIONS = Collections.unmodifiableList(Arrays.asList(COLOUR, OPACITY));
    /** RGB per choice after "game", in the order of {@link #COLOUR}. */
    private static final int[] RGB = {0xFFFFFF, 0xFF0000, 0xFF8000, 0xFFFF00, 0x00FF00, 0x00FFFF, 0x0000FF, 0x8000FF};

    private boolean custom;
    private int rgb;
    private int alpha = 102;

    public BlockOutlineTweak() {
        super("block_outline", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        int choice = cfg.choice(COLOUR);
        custom = choice >= 1 && choice <= RGB.length;
        rgb = custom ? RGB[choice - 1] : 0;
        int opacity = Math.max(10, Math.min(100, cfg.integer(OPACITY)));
        alpha = Math.round(opacity * 255 / 100f);
    }

    /** The outline's ARGB for the game's ARGB passed in. */
    public int color(int gameArgb) {
        if (!active()) {
            return gameArgb;
        }
        return alpha << 24 | (custom ? rgb : gameArgb & 0xFFFFFF);
    }
}
