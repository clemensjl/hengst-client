package io.github.clemensjl.hengst.mod.common.hud.modules;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.hud.TextHudModule;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import java.util.Arrays;
import java.util.EnumSet;
import java.util.List;

/**
 * Combo counter (feature 12): "Combo: 3" counts the player's attacks on one entity in a row. The adapters report each
 * attack the client sends on an entity ({@link io.github.clemensjl.hengst.mod.common.HengstCore#onAttack}) with the
 * target's entity id; nothing else is read about the target. An attack on the same target at most 3 s after the
 * previous one adds one, any other attack starts again at 1. The combo ends (0) when the player takes damage (the
 * player's hurt animation starts: {@link GameView#playerHurtTime()} rises), 3 s after the last attack, in a new world
 * and when the feature is switched off. It counts what the client sends, not what the server accepted as a hit: a
 * client never learns that reliably, and showing it would need information beyond vanilla.
 *
 * <p>{@code hide_when_zero} (on): without a combo the module has no size; off, it shows "Combo: 0". The text is built
 * in the tick, only when the shown count changes; {@link #onAttack} only counts and allocates nothing.
 */
public final class ComboModule extends TextHudModule {
    public static final int NUMBER = 12;
    private static final OptionSpec HIDE_WHEN_ZERO = OptionSpec.toggle("hide_when_zero", true);
    private static final List<OptionSpec> OPTIONS = Arrays.asList(HIDE_WHEN_ZERO);
    static final long WINDOW_NANOS = 3_000_000_000L;
    private static final String PREFIX = "Combo: ";

    private final StringBuilder sb = new StringBuilder(24);
    private int count;
    private int target;
    private long lastHitNanos;
    private int lastHurtTime;
    private Object world;
    private int shownCount = -1;
    private boolean shownHide;

    public ComboModule() {
        super("combo", NUMBER, EnumSet.of(GameVersion.V1_8_9, GameVersion.V1_21_11, GameVersion.V26_3));
    }

    @Override
    public Anchor defaultAnchor() {
        return Anchor.TOP_RIGHT;
    }

    @Override
    public int defaultOffsetX() {
        return -2;
    }

    @Override
    public int defaultOffsetY() {
        return 122;
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    /** One attack on the entity with this id, at {@code nowNanos} of the core's time source. Allocation free. */
    public void onAttack(int targetId, long nowNanos) {
        if (count > 0 && targetId == target && nowNanos - lastHitNanos <= WINDOW_NANOS) {
            if (count < Integer.MAX_VALUE) {
                count++;
            }
        } else {
            count = 1;
            target = targetId;
        }
        lastHitNanos = nowNanos;
    }

    /** A switch-off ends the combo; other configuration passes keep it. */
    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        if (!cfg.enabled()) {
            count = 0;
        }
    }

    /** A lock (spec 9) or any other stop ends the combo. */
    @Override
    public void onGateChanged(boolean active) {
        if (!active) {
            count = 0;
        }
    }

    @Override
    public void tick(HudContext ctx, ModuleConfig cfg) {
        GameView game = ctx.platform().game();
        boolean hide = cfg.bool(HIDE_WHEN_ZERO);
        if (!game.inWorld()) {
            count = 0;
            world = null;
            lastHurtTime = 0;
            show(0, true);
            return;
        }
        Object w = game.worldIdentity();
        if (w != world) {
            if (world != null) { // a new world; the first one seen after leaving one starts from 0 anyway
                count = 0;
            }
            world = w;
        }
        int hurt = game.playerHurtTime();
        if (hurt > lastHurtTime) {
            count = 0;
        }
        lastHurtTime = hurt;
        if (count > 0 && ctx.time().nanoTime() - lastHitNanos > WINDOW_NANOS) {
            count = 0;
        }
        show(count, hide);
    }

    private void show(int n, boolean hide) {
        if (n == shownCount && hide == shownHide) {
            return;
        }
        shownCount = n;
        shownHide = hide;
        if (n == 0 && hide) {
            setText("");
            return;
        }
        sb.setLength(0);
        sb.append(PREFIX).append(n);
        setText(sb.toString());
    }
}
