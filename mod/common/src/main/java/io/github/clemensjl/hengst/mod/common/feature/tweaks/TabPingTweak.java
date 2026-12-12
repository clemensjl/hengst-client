package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * 19: the latency the server reports for each player, as a number in milliseconds instead of the game's signal bars
 * in the player list (the same value the bars are drawn from). While {@link #active()} the adapter draws
 * {@link #text} in {@link #colour} where the game would draw the bars, right-aligned to the bars' right edge.
 * Client (render) thread only.
 */
public final class TabPingTweak extends VanillaTweak {
    public static final int NUMBER = 19;
    public static final OptionSpec COLOUR = OptionSpec.toggle("colour", true);
    public static final int WHITE = 0xFFFFFFFF;
    public static final int GREY = 0xFFAAAAAA;
    public static final int GREEN = 0xFF55FF55;
    public static final int YELLOW = 0xFFFFFF55;
    public static final int RED = 0xFFFF5555;
    /** The largest value with its own text; above it {@link #OVER} is shown. */
    public static final int MAX = 9999;
    private static final String UNKNOWN = "?";
    private static final String OVER = MAX + "+";

    // One text per value, filled on first need (at most once per value); allocated on the first number shown.
    private String[] texts;
    private int textsBuilt;
    private boolean colour = true;

    public TabPingTweak() {
        super("tab_ping", NUMBER, FeatureGroup.HUD, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return Collections.singletonList(COLOUR);
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        colour = cfg.bool(COLOUR);
    }

    /**
     * The text for a latency: the number, "?" for 0 or less (not measured yet), "9999+" above {@link #MAX}. A number
     * builds its String the first time it is asked for, never again; afterwards no allocation.
     */
    public String text(int ping) {
        if (ping <= 0) {
            return UNKNOWN;
        }
        if (ping > MAX) {
            return OVER;
        }
        String[] t = texts;
        if (t == null) {
            t = new String[MAX + 1];
            texts = t;
        }
        String s = t[ping];
        if (s == null) {
            s = Integer.toString(ping);
            t[ping] = s;
            textsBuilt++;
        }
        return s;
    }

    /**
     * The colour for a latency: with the option on green below 150 ms, yellow below 300 ms, red above, grey while
     * unknown; white for every value with the option off. The number stays the carrier of the information.
     */
    public int colour(int ping) {
        if (!colour) {
            return WHITE;
        }
        if (ping <= 0) {
            return GREY;
        }
        return ping < 150 ? GREEN : ping < 300 ? YELLOW : RED;
    }

    /** How many number texts were built; for tests. */
    int textsBuilt() {
        return textsBuilt;
    }
}
