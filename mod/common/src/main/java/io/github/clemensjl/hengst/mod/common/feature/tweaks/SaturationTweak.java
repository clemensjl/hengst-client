package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.hud.SaturationText;
import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * 20: the food saturation the server sends with every health update, shown next to the game's hunger bar: as a
 * number ("5.4") right of the bar, or as a thin bar in the free pixel row above it (4 px per point, from the bar's
 * right end, like the hunger icons fill). Nothing where the game draws no hunger bar (creative, spectator) or the health
 * of a ridden animal replaces it. Positions follow the game's hunger bar, the same on all three versions: it ends at
 * {@code width / 2 + 91}, its icons start at {@code height - 39}.
 */
public final class SaturationTweak extends VanillaTweak {
    public static final int NUMBER = 20;
    public static final OptionSpec STYLE = OptionSpec.choice("style", "text", "text", "bar");
    /** The game's gold text colour. */
    public static final int GOLD = 0xFFFFAA00;
    private static final int BAR_PX_PER_POINT = 4;
    private static final int BAR_MAX = 80;

    private final SaturationText text = new SaturationText();
    private boolean bar;
    private float shown;

    public SaturationTweak() {
        super("saturation", NUMBER, FeatureGroup.HUD, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return Collections.singletonList(STYLE);
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        bar = cfg.choice(STYLE) == 1;
    }

    /** Reads the value and rebuilds the text only if the shown tenth changed. */
    @Override
    public void tick(GameView game) {
        if (game.inWorld() && game.foodLevel() >= 0) {
            shown = game.saturation();
            text.update(shown);
        }
    }

    /** Draws the value of the last tick next to the hunger bar, or nothing (see the class comment). No allocation. */
    public void render(Canvas canvas, GameView game) {
        if (!game.inWorld() || game.hudHidden() || game.foodLevel() < 0 || game.vehicleHealthShown()) {
            return;
        }
        int right = canvas.width() / 2 + 91;
        int top = canvas.height() - 39;
        if (bar) {
            int len = Math.min(BAR_MAX, Math.round(Math.max(0f, shown) * BAR_PX_PER_POINT));
            if (len > 0) {
                canvas.fill(right - len, top - 1, right, top, GOLD);
            }
            return;
        }
        String s = text.text();
        if (s != null) {
            canvas.text(s, right + 2, top + 1, GOLD, true);
        }
    }
}
