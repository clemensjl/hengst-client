package io.github.clemensjl.hengst.mod.legacy;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.FreelookTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.HitboxTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.StaticFovTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ZoomTweak;
import net.legacyfabric.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.minecraft.client.MinecraftClient;
import net.minecraft.entity.Entity;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.player.ClientPlayerEntity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.util.math.Vec3d;

/**
 * The adapter side of the camera features of M4 on 1.8.9: 23 zoom, 24 freelook, 36 hitbox options and 39 static FOV.
 * The mixins ask here; every answer is the game's own value while the mod is off, the feature is not active (off,
 * unsupported or locked on this server) or no core exists.
 *
 * <p>Every entry checks {@link HengstLegacyMod#ENABLED} and {@link FeatureState#on} first. A failure is a hook failure
 * (logged once, a linkage error switches the mod off) and answers with the game's value. Client (render) thread only;
 * nothing here allocates.
 */
public final class LegacyCamera {
    /** {@code Entity.increaseTransforms}: degrees per unit of mouse movement. */
    static final double TURN_SCALE = 0.15;
    /** The view vector that makes the hitbox's look line zero long (eye to eye). */
    public static final Vec3d NO_LOOK = new Vec3d(0.0, 0.0, 0.0);

    private static final PerspectiveHold PERSPECTIVE = new PerspectiveHold();
    // The world FOV the hook answered last (for the in-game test); NaN before the first frame.
    private static float lastWorldFov = Float.NaN;

    private LegacyCamera() {}

    /** Inside HengstLegacyMod's hook registration, after the core's tick. */
    static void register() {
        ClientTickEvents.END_CLIENT_TICK.register(LegacyCamera::onEndTick);
    }

    private static boolean active(int number, HengstCore core) {
        return HengstLegacyMod.ENABLED && FeatureState.on(number) && core != null;
    }

    private static void failed(Throwable e) {
        HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
    }

    // ----- 23 zoom, 39 static FOV -----

    /** 23, from {@code GameRenderer.getFov} for the world (not the hand): divided by the factor while held. */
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

    /** 39, from the player's FOV modifier ({@code getSpeed}: speed, flying, bow): 1 while active. */
    public static float fovModifier(HengstCore core, float vanilla) {
        if (!active(StaticFovTweak.NUMBER, core)) {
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

    /** How the player is turned: {@code ClientPlayerEntity.increaseTransforms} in the game, a recorder in tests. */
    public interface Turn {
        void turn(float dx, float dy);
    }

    /** The local player's own turn (no capture: no allocation per call). */
    public static final Turn PLAYER = (dx, dy) -> {
        ClientPlayerEntity p = MinecraftClient.getInstance().player;
        if (p != null) {
            p.increaseTransforms(dx, dy);
        }
    };

    /**
     * 23 and 24, from {@code GameRenderer.render} in place of the player's turn: while freelook holds the camera the
     * movement turns the camera and the player stays; otherwise the player turns, slower while zooming. The game's
     * turn subtracts the vertical movement from the pitch, so the freelook pitch does too.
     */
    public static void turn(HengstCore core, float dx, float dy, Turn player) {
        double k = 1.0;
        try {
            k = mouseScale(core);
            if (active(FreelookTweak.NUMBER, core)
                    && core.freelookTweak().turn(dx * k * TURN_SCALE, -dy * k * TURN_SCALE)) {
                return;
            }
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            k = 1.0;
        }
        player.turn((float) (dx * k), (float) (dy * k));
    }

    /** 24, from the camera's reads of the camera entity's yaw; the freelook yaw while it holds the player's camera. */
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
    public static boolean playerCamera(MinecraftClient mc) {
        return mc.player != null && mc.getCameraEntity() == mc.player;
    }

    /** End of a client tick: third person while freelook wants it, and back afterwards. */
    private static void onEndTick(MinecraftClient mc) {
        if (!HengstLegacyMod.ENABLED || mc.options == null) {
            return;
        }
        try {
            int next = PERSPECTIVE.apply(thirdPerson(HengstLegacyMod.core()), mc.options.perspective);
            if (next >= 0) {
                mc.options.perspective = next;
            }
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
    }

    /**
     * The perspective freelook borrows ({@code GameOptions.perspective}: 0 first person, 1 third person back, 2 front).
     * From first person it switches to 1 and gives 0 back when freelook ends, unless the player changed the view in
     * between. A view that already is third person is left alone. Returns the view to set, or -1 for none.
     */
    static final class PerspectiveHold {
        private boolean borrowed;

        int apply(boolean want, int current) {
            if (want) {
                if (!borrowed && current == 0) {
                    borrowed = true;
                    return 1;
                }
                return -1;
            }
            if (borrowed) {
                borrowed = false;
                return current == 1 ? 0 : -1;
            }
            return -1;
        }
    }

    // ----- 36 hitbox options -----

    /** The kind of an entity for the hitbox filter: players, other living entities, everything else. */
    public static int hitboxKind(Entity entity) {
        if (entity instanceof PlayerEntity) {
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

    /** 36: the box colour (ARGB); the game's while the option is "game" or the tweak is inactive. */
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

    /**
     * 36: one channel (0..255) of the box colour for the game's {@code drawBox(box, r, g, b, a)}; {@code shift} 16 red,
     * 8 green, 0 blue, 24 alpha. The game draws the box white (255 each).
     */
    public static int hitboxChannel(HengstCore core, int shift, int vanilla) {
        if (!active(HitboxTweak.NUMBER, core)) {
            return vanilla;
        }
        return (hitboxColor(core, 0xFFFFFFFF) >>> shift) & 0xFF;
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

    /** 36: the view direction line is drawn. */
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
