package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.hud.CrosshairModel;
import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import java.util.Arrays;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * 26: an adjustable crosshair in place of the game's: shape, arm length, thickness, gap, colour and a black outline,
 * no pixel editor. The adapter calls the core where the game would draw its normal crosshair (first person, not the
 * debug axes of F3, not as a spectator without a target); the core draws this one there unless F1 is on, a screen is
 * open or there is no world. Drawn with {@link Canvas#fill} from a {@link CrosshairModel} that is rebuilt only when an
 * option changes.
 */
public final class CrosshairTweak extends VanillaTweak {
    public static final int NUMBER = 26;
    /** Values in the order of the {@link CrosshairModel} shape constants. */
    public static final OptionSpec SHAPE = OptionSpec.choice("shape", "cross", "cross", "dot", "cross_dot", "circle");
    public static final OptionSpec LENGTH = OptionSpec.intRange("length", 4, 1, 10);
    public static final OptionSpec THICKNESS = OptionSpec.intRange("thickness", 1, 1, 4);
    public static final OptionSpec GAP = OptionSpec.intRange("gap", 1, 0, 8);
    /** The palette of the HUD text colours in the settings, in the same order. */
    public static final OptionSpec COLOUR =
            OptionSpec.choice("colour", "white", "white", "yellow", "lime", "aqua", "red", "orange", "gray", "black");
    public static final OptionSpec OUTLINE = OptionSpec.toggle("outline", true);
    /** ARGB per {@link #COLOUR} value, index for index (the settings' text colour table). */
    static final int[] COLOURS = {
        0xFFFFFFFF, 0xFFFFFF55, 0xFF55FF55, 0xFF55FFFF, 0xFFFF5555, 0xFFFFAA00, 0xFFAAAAAA, 0xFF000000
    };
    private static final List<OptionSpec> OPTIONS =
            Collections.unmodifiableList(Arrays.asList(SHAPE, LENGTH, THICKNESS, GAP, COLOUR, OUTLINE));

    private final CrosshairModel model = new CrosshairModel();

    public CrosshairTweak() {
        super("crosshair", NUMBER, FeatureGroup.HUD, EnumSet.allOf(GameVersion.class));
        configure(model, ModuleConfig.defaults());
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        configure(model, cfg);
    }

    /**
     * Sets a model from a stored entry; rebuilds it only if a value changed. Allocation free when nothing changed (the
     * settings preview calls it every frame). Returns whether it rebuilt.
     */
    public static boolean configure(CrosshairModel m, ModuleConfig cfg) {
        return m.configure(cfg.choice(SHAPE), cfg.integer(LENGTH), cfg.integer(THICKNESS), cfg.integer(GAP),
                cfg.bool(OUTLINE), COLOURS[cfg.choice(COLOUR)]);
    }

    /** The model of the applied options. */
    public CrosshairModel model() {
        return model;
    }

    /**
     * Draws the crosshair centred where the game centres its own ({@code (width - 1) / 2}, {@code (height - 1) / 2}),
     * or nothing under F1, with a screen open or outside a world. No allocation.
     */
    public void render(Canvas canvas, GameView game) {
        if (!game.inWorld() || game.hudHidden() || game.screenOpen()) {
            return;
        }
        model.draw(canvas, (canvas.width() - 1) / 2, (canvas.height() - 1) / 2);
    }
}
