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
 * Hitbox options (feature 36): recolours and filters the game's own hitboxes (F3+B). It shows nothing F3+B does not:
 * the adapters ask it only inside the game's hitbox drawing, which runs only while F3+B is on. {@code colour} ("game"
 * keeps the game's colours) replaces the box colour; {@code players}, {@code mobs} and {@code others} (all on) choose
 * which entities get a box; {@code eye_height} and {@code look_line} (on) keep the eye-height mark and the look line.
 * Every query answers the game's behaviour while inactive. Allocation free.
 */
public final class HitboxTweak extends VanillaTweak {
    public static final int NUMBER = 36;
    public static final int KIND_PLAYER = 0;
    public static final int KIND_MOB = 1;
    public static final int KIND_OTHER = 2;
    public static final OptionSpec COLOUR = OptionSpec.choice("colour", "game",
            "game", "white", "red", "orange", "yellow", "lime", "aqua", "blue", "purple");
    public static final OptionSpec PLAYERS = OptionSpec.toggle("players", true);
    public static final OptionSpec MOBS = OptionSpec.toggle("mobs", true);
    public static final OptionSpec OTHERS = OptionSpec.toggle("others", true);
    public static final OptionSpec EYE_HEIGHT = OptionSpec.toggle("eye_height", true);
    public static final OptionSpec LOOK_LINE = OptionSpec.toggle("look_line", true);
    private static final List<OptionSpec> OPTIONS = Collections.unmodifiableList(
            Arrays.asList(COLOUR, PLAYERS, MOBS, OTHERS, EYE_HEIGHT, LOOK_LINE));
    /** RGB per choice after "game", in the order of {@link #COLOUR}. */
    private static final int[] RGB = {0xFFFFFF, 0xFF0000, 0xFF8000, 0xFFFF00, 0x00FF00, 0x00FFFF, 0x0000FF, 0x8000FF};

    private int argb = -1;
    private boolean custom; // false: the game's colour ("white" is -1 too, so the flag decides)
    private boolean players = true;
    private boolean mobs = true;
    private boolean others = true;
    private boolean eyeHeight = true;
    private boolean lookLine = true;

    public HitboxTweak() {
        super("hitboxes", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        int choice = cfg.choice(COLOUR);
        custom = choice >= 1 && choice <= RGB.length;
        argb = custom ? 0xFF000000 | RGB[choice - 1] : -1;
        players = cfg.bool(PLAYERS);
        mobs = cfg.bool(MOBS);
        others = cfg.bool(OTHERS);
        eyeHeight = cfg.bool(EYE_HEIGHT);
        lookLine = cfg.bool(LOOK_LINE);
    }

    /** Whether an entity of this kind gets its box; unknown kinds count as {@link #KIND_OTHER}. */
    public boolean shown(int kind) {
        if (!active()) {
            return true;
        }
        return kind == KIND_PLAYER ? players : kind == KIND_MOB ? mobs : others;
    }

    /** The box colour (ARGB) for the game's colour passed in. */
    public int boxColor(int gameArgb) {
        return active() && custom ? argb : gameArgb;
    }

    public boolean eyeHeight() {
        return !active() || eyeHeight;
    }

    public boolean lookLine() {
        return !active() || lookLine;
    }
}
