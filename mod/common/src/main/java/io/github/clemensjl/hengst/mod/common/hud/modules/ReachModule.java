package io.github.clemensjl.hengst.mod.common.hud.modules;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.hud.TextHudModule;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.EnumSet;

/**
 * Reach display (feature 13): "Reach: 3.14", the distance in blocks from the player's eyes to the point where the
 * crosshair met the attacked entity, for the client's last attack. Only a display: nothing about the attack changes.
 * The adapters measure it in the attack hook of M3 and pass it to
 * {@link io.github.clemensjl.hengst.mod.common.HengstCore#onReach}, which accepts only finite values from 0 to 64.
 * Shown for 3 s after the last attack, then the module has no size. The text is built in the tick, only when the value
 * changes; {@link #onReach} allocates nothing. Lockable (spec 9: Hypixel bans distance displays).
 */
public final class ReachModule extends TextHudModule {
    public static final int NUMBER = 13;
    static final long SHOW_NANOS = 3_000_000_000L;
    private static final String PREFIX = "Reach: ";

    private final StringBuilder sb = new StringBuilder(24);
    private int hundredths = -1; // -1: nothing to show
    private long lastNanos;
    private int shown = -2;

    public ReachModule() {
        super("reach", NUMBER, EnumSet.of(GameVersion.V1_8_9, GameVersion.V1_21_11, GameVersion.V26_3));
    }

    @Override
    public Anchor defaultAnchor() {
        return Anchor.TOP_CENTER;
    }

    @Override
    public int defaultOffsetX() {
        return 0;
    }

    /** Below one boss bar and the coordinates line; the right column is full down to the armor. */
    @Override
    public int defaultOffsetY() {
        return 44;
    }

    /** One measured attack; the core has checked the range. Allocation free. */
    public void onReach(double distance, long nowNanos) {
        hundredths = (int) Math.round(distance * 100.0);
        lastNanos = nowNanos;
    }

    /** A switch-off forgets the last value. */
    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        if (!cfg.enabled()) {
            hundredths = -1;
        }
    }

    @Override
    public void onGateChanged(boolean active) {
        if (!active) {
            hundredths = -1;
        }
    }

    @Override
    public void tick(HudContext ctx, ModuleConfig cfg) {
        if (hundredths >= 0 && ctx.time().nanoTime() - lastNanos > SHOW_NANOS) {
            hundredths = -1;
        }
        int v = hundredths;
        if (v == shown) {
            return;
        }
        shown = v;
        if (v < 0) {
            setText("");
            return;
        }
        sb.setLength(0);
        sb.append(PREFIX).append(v / 100).append('.');
        int frac = v % 100;
        if (frac < 10) {
            sb.append('0');
        }
        sb.append(frac);
        setText(sb.toString());
    }
}
