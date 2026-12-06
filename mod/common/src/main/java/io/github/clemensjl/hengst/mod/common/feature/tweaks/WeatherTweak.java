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
 * Weather (feature 34), client only: rain and thunder as the client draws them follow {@code weather} ("clear",
 * "rain", "thunder"; default "clear"). The adapters pass the client level's rain and thunder strength (0 to 1) through
 * {@link #rain} and {@link #thunder}; the server's weather stays. Biomes without rain still show none. Allocation free.
 */
public final class WeatherTweak extends VanillaTweak {
    public static final int NUMBER = 34;
    public static final OptionSpec WEATHER = OptionSpec.choice("weather", "clear", "clear", "rain", "thunder");
    private static final List<OptionSpec> OPTIONS = Collections.singletonList(WEATHER);

    private float rain;
    private float thunder;

    public WeatherTweak() {
        super("weather", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public String hintKey() {
        return "hengst.hint.weather";
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        int choice = cfg.choice(WEATHER);
        rain = choice >= 1 ? 1f : 0f;
        thunder = choice == 2 ? 1f : 0f;
    }

    public float rain(float game) {
        return active() ? rain : game;
    }

    public float thunder(float game) {
        return active() ? thunder : game;
    }
}
