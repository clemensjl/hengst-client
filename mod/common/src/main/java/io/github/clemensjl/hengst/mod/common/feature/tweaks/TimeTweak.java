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
 * Time (feature 33), client only: the sky, sun and light show the hour {@code hour} (0 to 23, default 12). The adapters
 * pass the client's day time in ticks (tick 0 is 6:00, a day has 24000) through {@link #dayTime} where the client draws
 * from it; the server's time, the world and everything the server decides stay untouched. The day count stays, so the
 * moon phase still follows the server. Allocation free.
 */
public final class TimeTweak extends VanillaTweak {
    public static final int NUMBER = 33;
    public static final OptionSpec HOUR = OptionSpec.intRange("hour", 12, 0, 23);
    private static final List<OptionSpec> OPTIONS = Collections.singletonList(HOUR);
    static final long DAY = 24_000L;

    private long target = 6_000L;

    public TimeTweak() {
        super("time", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public String hintKey() {
        return "hengst.hint.time";
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        int hour = Math.max(0, Math.min(23, cfg.integer(HOUR)));
        target = Math.floorMod((hour - 6) * 1000L, DAY);
    }

    /** The day time the client draws with: the chosen hour of the same day while active. */
    public long dayTime(long game) {
        return active() ? game - Math.floorMod(game, DAY) + target : game;
    }
}
