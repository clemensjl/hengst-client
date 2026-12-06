package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.EnumSet;

/**
 * TNT countdown (feature 37): primed TNT shows the seconds until it explodes, from the fuse the server syncs to every
 * client (vanilla information). {@link #label} gives the seconds with one decimal, rounded up (80 ticks: "4.0"); each
 * value is built once and kept, up to {@link #MAX_TICKS}, beyond which one shared "60.0+" stands. {@link #colour} is
 * green above 2 s, yellow above 1 s, red below. No options. Client thread only; allocates only a label not seen before.
 */
public final class TntCountdownTweak extends VanillaTweak {
    public static final int NUMBER = 37;
    /** 60 s: longer fuses (only set by commands) share one label. */
    public static final int MAX_TICKS = 1200;
    private static final String OVER = "60.0+";

    private final String[] labels = new String[MAX_TICKS + 1];

    public TntCountdownTweak() {
        super("tnt_countdown", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    /** Whether the adapters draw the countdown. */
    public boolean shown() {
        return active();
    }

    /** Seconds left for {@code fuseTicks}, one decimal rounded up; below zero counts as zero. */
    public String label(int fuseTicks) {
        if (fuseTicks > MAX_TICKS) {
            return OVER;
        }
        int t = Math.max(0, fuseTicks);
        String s = labels[t];
        if (s == null) {
            int tenths = (t + 1) / 2;
            s = (tenths / 10) + "." + (tenths % 10);
            labels[t] = s;
        }
        return s;
    }

    /** RGB of the label: green above 40 ticks, yellow above 20, red otherwise. */
    public int colour(int fuseTicks) {
        return fuseTicks > 40 ? 0x55FF55 : fuseTicks > 20 ? 0xFFFF55 : 0xFF5555;
    }
}
