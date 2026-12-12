package io.github.clemensjl.hengst.mod.modern;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.FreelookTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.HitboxTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.StaticFovTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ZoomTweak;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.minecraft.client.CameraType;
import net.minecraft.client.Minecraft;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.player.Player;

/**
 * The adapter side of the camera features of M4 on 1.21.11 and 26.3: 23 zoom, 24 freelook, 36 hitbox options and
 * 39 static FOV. The mixins ask here; every answer is the game's own value while the mod is off, the feature is not
 * active (off, unsupported or locked on this server) or no core exists.
 *
 * <p>Every entry checks {@link HengstModernMod#ENABLED} and {@link FeatureState#on} first. A failure is a hook failure
 * (logged once, a linkage error switches the mod off) and answers with the game's value. Client (render) thread only;
 * nothing here allocates.
 */
public final class ModernCamera {
    /** {@code Entity.turn}: degrees per unit of mouse movement. */
    static final double TURN_SCALE = 0.15;

    private static final PerspectiveHold PERSPECTIVE = new PerspectiveHold();
    // The world FOV the hook answered last (for the in-game test); NaN before the first frame.
    private static float lastWorldFov = Float.NaN;

    private ModernCamera() {}

    /** Inside HengstModernMod's hook registration. */
    static void register() {
        ClientTickEvents.END_CLIENT_TICK.register(ModernCamera::onEndTick);
    }

    private static boolean active(int number, HengstCore core) {
        return HengstModernMod.ENABLED && FeatureState.on(number) && core != null;
    }

    private static void failed(Throwable e) {
        HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
    }

    // ----- 23 zoom, 39 static FOV -----

    /** 23, from the world FOV (not the hand's): divided by the factor while the zoom key is held. */
    public static float worldFov(HengstCore core, float vanilla) {
        float fov = vanilla;
        if (active(ZoomTweak.NUMBER, core)) {
            try {
                fov = core.zoomTweak().fov(vanilla);
            } catch (RuntimeException | LinkageError e) {
                failed(e);
                fov = vanilla;
            }
        }
        lastWorldFov = fov;
        return fov;
    }

    /** 23: the factor for the player's turn from the mouse; 1 while not zooming or slow_mouse is off. */
    public static double mouseScale(HengstCore core) {
        if (!active(ZoomTweak.NUMBER, core)) {
            return 1.0;
        }
        try {
            return core.zoomTweak().mouseScale();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return 1.0;
        }
    }

    /** 39, from the player's FOV modifier (speed, flying, bow): 1 while active; the spyglass keeps its own. */
    public static float fovModifier(HengstCore core, float vanilla, boolean scoping) {
        if (scoping || !active(StaticFovTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.staticFovTweak().fovModifier(vanilla);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** The world FOV the hook answered last, for the in-game test. */
    static float lastWorldFov() {
        return lastWorldFov;
    }

    // ----- 24 freelook and the zoom's mouse -----

    /** How the player is turned: {@code LocalPlayer.turn} in the game, a recorder in the tests. */
    public interface Turn {
        void turn(double dx, double dy);
    }

    /** The local player's own turn (no capture: no allocation per call). */
    public static final Turn PLAYER = (dx, dy) -> {
        LocalPlayer p = Minecraft.getInstance().player;
        if (p != null) {
            p.turn(dx, dy);
        }
    };

    /**
     * 23 and 24, from {@code MouseHandler.turnPlayer} in place of the player's turn: while freelook holds the camera
     * the movement turns the camera and the player stays; otherwise the player turns, slower while zooming.
     */
    public static void turn(HengstCore core, double dx, double dy, Turn player) {
        double k = 1.0;
        try {
            k = mouseScale(core);
            if (active(FreelookTweak.NUMBER, core)
                    && core.freelookTweak().turn(dx * k * TURN_SCALE, dy * k * TURN_SCALE)) {
                return;
            }
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            k = 1.0;
        }
        player.turn(dx * k, dy * k);
    }

    /** 24, from the camera's yaw read off the camera entity; the freelook yaw while it holds the player's camera. */
    public static float cameraYaw(HengstCore core, boolean playerCamera, float vanilla) {
        if (!playerCamera || !active(FreelookTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            FreelookTweak t = core.freelookTweak();
            return t.decoupled() ? t.yaw() : vanilla;
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** 24, the pitch counterpart of {@link #cameraYaw}. */
    public static float cameraPitch(HengstCore core, boolean playerCamera, float vanilla) {
        if (!playerCamera || !active(FreelookTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            FreelookTweak t = core.freelookTweak();
            return t.decoupled() ? t.pitch() : vanilla;
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** 24: freelook wants the third person view now. */
    public static boolean thirdPerson(HengstCore core) {
        if (!active(FreelookTweak.NUMBER, core)) {
            return false;
        }
        try {
            return core.freelookTweak().thirdPerson();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return false;
        }
    }

    /** The camera entity is the local player (the freelook camera never follows a spectated entity). */
    public static boolean playerCamera(Minecraft mc) {
        return mc.player != null && mc.getCameraEntity() == mc.player;
    }

    /** End of a client tick: switches to the third person view while freelook wants it, and back afterwards. */
    private static void onEndTick(Minecraft mc) {
        if (!HengstModernMod.ENABLED || mc.options == null) {
            return;
        }
        try {
            CameraType next = PERSPECTIVE.apply(thirdPerson(HengstModernMod.core()), mc.options.getCameraType());
            if (next != null) {
                mc.options.setCameraType(next);
            }
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
    }

    /**
     * The perspective freelook borrows. From first person it switches to third person (back) and gives first person
     * back when freelook ends, unless the player changed the view in between: then the player's choice stays. A view
     * that already is third person is left alone. Returns the view to set, or null for none.
     */
    static final class PerspectiveHold {
        private boolean borrowed;

        CameraType apply(boolean want, CameraType current) {
            if (want) {
                if (!borrowed && current == CameraType.FIRST_PERSON) {
                    borrowed = true;
                    return CameraType.THIRD_PERSON_BACK;
                }
                return null;
            }
            if (borrowed) {
                borrowed = false;
                return current == CameraType.THIRD_PERSON_BACK ? CameraType.FIRST_PERSON : null;
            }
            return null;
        }
    }

    // ----- 36 hitbox options -----

    /** The kind of an entity for the hitbox filter: players, other living entities, everything else. */
    public static int hitboxKind(Entity entity) {
        if (entity instanceof Player) {
            return HitboxTweak.KIND_PLAYER;
        }
        return entity instanceof LivingEntity ? HitboxTweak.KIND_MOB : HitboxTweak.KIND_OTHER;
    }

    /** 36: false when the filter hides hitboxes of this kind. */
    public static boolean hitboxShown(HengstCore core, int kind) {
        if (!active(HitboxTweak.NUMBER, core)) {
            return true;
        }
        try {
            return core.hitboxTweak().shown(kind);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return true;
        }
    }

    /** 36: the main box colour (ARGB); the game's while the option is "game" or the tweak is inactive. */
    public static int hitboxColor(HengstCore core, int vanilla) {
        if (!active(HitboxTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.hitboxTweak().boxColor(vanilla);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** 36: the eye height box is drawn. */
    public static boolean eyeHeightShown(HengstCore core) {
        if (!active(HitboxTweak.NUMBER, core)) {
            return true;
        }
        try {
            return core.hitboxTweak().eyeHeight();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return true;
        }
    }

    /** 36: the view direction arrow is drawn. */
    public static boolean lookLineShown(HengstCore core) {
        if (!active(HitboxTweak.NUMBER, core)) {
            return true;
        }
        try {
            return core.hitboxTweak().lookLine();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return true;
        }
    }
}
