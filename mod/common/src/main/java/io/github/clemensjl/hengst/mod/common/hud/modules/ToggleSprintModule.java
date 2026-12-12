package io.github.clemensjl.hengst.mod.common.hud.modules;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.DefaultKey;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.hud.TextHudModule;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Arrays;
import java.util.EnumSet;
import java.util.List;

/**
 * Toggle sprint and sneak (feature 41). Two keys of its own, unbound by default: each press switches holding the
 * game's sprint or sneak key on or off. {@code always_sprint} (off) holds sprint the whole time. The adapters ask the
 * core every tick ({@link io.github.clemensjl.hengst.mod.common.HengstCore#forceSprintKey},
 * {@link io.github.clemensjl.hengst.mod.common.HengstCore#forceSneakKey}) and keep the game's key held down while the
 * answer is true; the game then sprints or sneaks exactly as with the key held by hand (no sprint while hungry, in
 * water and so on). Only in a world without a screen; switched off, both toggles drop.
 *
 * <p>The module also shows a line while something is held: "Sprinting", "Auto sprint" or "Sneaking"; sneaking stops a
 * sprint, so the sneak line wins. Nothing held: size 0. The texts come from the language file (at most 11 characters,
 * so the line fits left of the server address at the smallest GUI) and are only swapped when the state or the
 * language changes.
 */
public final class ToggleSprintModule extends TextHudModule {
    public static final int NUMBER = 41;
    private static final OptionSpec ALWAYS_SPRINT = OptionSpec.toggle("always_sprint", false);
    private static final List<OptionSpec> OPTIONS = Arrays.asList(ALWAYS_SPRINT);
    private static final List<KeySpec> KEYS = Arrays.asList(
            new KeySpec("toggle_sprint.sprint", DefaultKey.NONE, KeySpec.Mode.PRESS),
            new KeySpec("toggle_sprint.sneak", DefaultKey.NONE, KeySpec.Mode.PRESS));
    private static final int KEY_SPRINT = 0;
    private static final int KEY_SNEAK = 1;
    private static final int NONE = 0;
    private static final int SPRINT_TOGGLED = 1;
    private static final int SPRINT_ALWAYS = 2;
    private static final int SNEAK_TOGGLED = 3;
    private static final String[] TEXT_KEYS = {
        null, "hengst.text.toggle_sprint.sprint_toggled", "hengst.text.toggle_sprint.sprint_always",
        "hengst.text.toggle_sprint.sneak_toggled"
    };

    private volatile boolean sprintToggled;
    private volatile boolean sneakToggled;
    private volatile boolean alwaysSprint;
    private int shownState = -1;
    private int shownGeneration = -1;

    public ToggleSprintModule() {
        super("toggle_sprint", NUMBER, FeatureGroup.COMFORT,
                EnumSet.of(GameVersion.V1_8_9, GameVersion.V1_21_11, GameVersion.V26_3));
    }

    @Override
    public Anchor defaultAnchor() {
        return Anchor.TOP_LEFT;
    }

    @Override
    public int defaultOffsetX() {
        return 2;
    }

    @Override
    public int defaultOffsetY() {
        return 86;
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    /** The keys are unbound by default, so the settings tell the player where to bind them. */
    @Override
    public String hintKey() {
        return "hengst.hint.toggle_sprint";
    }

    @Override
    public List<KeySpec> keys() {
        return KEYS;
    }

    @Override
    public void onKey(int key, boolean down, long nowNanos) {
        if (!down) {
            return;
        }
        if (key == KEY_SPRINT) {
            sprintToggled = !sprintToggled;
        } else if (key == KEY_SNEAK) {
            sneakToggled = !sneakToggled;
        }
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        alwaysSprint = cfg.bool(ALWAYS_SPRINT);
        if (!cfg.enabled()) {
            sprintToggled = false;
            sneakToggled = false;
        }
    }

    /** A lock (spec 9) drops both toggles: after leaving the server the player toggles again. */
    @Override
    public void onGateChanged(boolean active) {
        if (!active) {
            sprintToggled = false;
            sneakToggled = false;
        }
    }

    /** Whether the module holds sprint now (a toggle or "always"); the core adds the world and screen checks. */
    public boolean sprintHeld() {
        return alwaysSprint || sprintToggled;
    }

    /** Whether the module holds sneak now; the core adds the world and screen checks. */
    public boolean sneakHeld() {
        return sneakToggled;
    }

    @Override
    public void tick(HudContext ctx, ModuleConfig cfg) {
        int state = sneakToggled ? SNEAK_TOGGLED : alwaysSprint ? SPRINT_ALWAYS : sprintToggled ? SPRINT_TOGGLED : NONE;
        int generation = ctx.languageGeneration();
        if (state == shownState && generation == shownGeneration) {
            return;
        }
        shownState = state;
        shownGeneration = generation;
        setText(state == NONE ? "" : ctx.i18n().get(TEXT_KEYS[state]));
    }
}
