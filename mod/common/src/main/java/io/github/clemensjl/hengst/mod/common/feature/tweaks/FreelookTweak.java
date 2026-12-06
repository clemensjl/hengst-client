package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.DefaultKey;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * Freelook (feature 24): while its key is held (HOLD, unbound by default) the camera turns with the mouse and the player
 * keeps facing and walking where they did; on release the camera is back behind the player's eyes. The camera starts at
 * the player's view in the first tick after the press. With {@code third_person} (on) the adapters show the third person
 * view while it lasts and restore the player's choice afterwards.
 *
 * <p>Adapters: the mouse turn goes to {@link #turn} first (degrees, already scaled like the game's 0.15 factor); when it
 * returns true the player is not turned. The camera takes {@link #yaw} and {@link #pitch} while {@link #decoupled}. A
 * lock (spec 9: Hypixel and MCC Island ban it) or a switch-off ends it at once. Client thread; allocation free.
 */
public final class FreelookTweak extends VanillaTweak {
    public static final int NUMBER = 24;
    public static final OptionSpec THIRD_PERSON = OptionSpec.toggle("third_person", true);
    private static final List<OptionSpec> OPTIONS = Collections.singletonList(THIRD_PERSON);
    private static final List<KeySpec> KEYS =
            Collections.singletonList(new KeySpec("freelook.hold", DefaultKey.NONE, KeySpec.Mode.HOLD));

    private volatile boolean held;
    private volatile boolean engaged;
    private boolean thirdPerson = true;
    private float yaw;
    private float pitch;

    public FreelookTweak() {
        super("freelook", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public List<KeySpec> keys() {
        return KEYS;
    }

    @Override
    public String hintKey() {
        return "hengst.hint.freelook";
    }

    @Override
    public void onKey(int key, boolean down, long nowNanos) {
        held = down;
        if (!down) {
            engaged = false;
        }
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        thirdPerson = cfg.bool(THIRD_PERSON);
        if (!cfg.enabled()) {
            release();
        }
    }

    @Override
    public void onGateChanged(boolean active) {
        if (!active) {
            release();
        }
    }

    private void release() {
        held = false;
        engaged = false;
    }

    /** Takes the player's view as the camera's start in the first tick after the press. */
    @Override
    public void tick(GameView game) {
        if (held && !engaged) {
            yaw = game.playerYaw();
            pitch = clampPitch(game.playerPitch());
            engaged = true;
        }
    }

    /** The camera is decoupled from the player now. */
    public boolean decoupled() {
        return engaged && active();
    }

    /** Whether the adapters show the third person view now. */
    public boolean thirdPerson() {
        return thirdPerson && decoupled();
    }

    /**
     * Turns the camera by these degrees if decoupled and returns true (the player must not turn); false otherwise. A
     * delta that is not finite is consumed without effect.
     */
    public boolean turn(double dYaw, double dPitch) {
        if (!decoupled()) {
            return false;
        }
        if (Double.isNaN(dYaw) || Double.isInfinite(dYaw) || Double.isNaN(dPitch) || Double.isInfinite(dPitch)) {
            return true;
        }
        yaw = (float) (yaw + dYaw);
        pitch = clampPitch((float) (pitch + dPitch));
        return true;
    }

    private static float clampPitch(float p) {
        return p < -90f ? -90f : p > 90f ? 90f : p;
    }

    public float yaw() {
        return yaw;
    }

    public float pitch() {
        return pitch;
    }
}
