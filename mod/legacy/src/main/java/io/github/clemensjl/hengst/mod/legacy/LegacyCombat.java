package io.github.clemensjl.hengst.mod.legacy;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.HitColorTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.OldAnimationsTweak;
import io.github.clemensjl.hengst.mod.common.hud.modules.ComboModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.ReachModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.ToggleSprintModule;
import io.github.clemensjl.hengst.mod.legacy.mixin.KeyBindingAccessor;
import net.legacyfabric.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.option.KeyBinding;

/**
 * The adapter side of M3 on 1.8.9: 12 combo (attacks), 27 hit colour (the hurt tint of living entities), 30 old
 * animations (the swing while blocking), 41 toggle sprint and sneak (the game's two keys). The item counter reads
 * through {@link LegacyItems}; 22 cooldowns does not exist in this version (no item cooldowns).
 *
 * <p>Every entry checks {@link HengstLegacyMod#ENABLED} and {@link FeatureState#on} first and answers with the game's
 * value while either is false; a failure is a hook failure (logged once, a linkage error switches the mod off). Client
 * thread only; nothing here allocates.
 */
public final class LegacyCombat {
    private static final DownWriter WRITER = LegacyCombat::writeDown;
    static final KeyHold SPRINT = new KeyHold();
    static final KeyHold SNEAK = new KeyHold();

    private LegacyCombat() {}

    /** Inside HengstLegacyMod's hook registration. */
    static void register() {
        ClientTickEvents.START_CLIENT_TICK.register(LegacyCombat::onStartTick);
    }

    private static void failed(Throwable e) {
        HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
    }

    // ----- 12 combo -----

    /**
     * 12: from the head of {@code ClientPlayerInteractionManager.attackEntity}, the client's own attack (it sends the
     * attack packet right after). Ignored while the combo counter is off.
     */
    public static void attack(HengstCore core, int entityId) {
        if (!LegacyTweaks.active(ComboModule.NUMBER, core)) {
            return;
        }
        try {
            core.onAttack(entityId);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
    }

    // ----- 13 reach -----

    private static double lastReach = -1.0;

    /**
     * 13: from the same attack hook, the distance from the eyes to the point the crosshair hit; ignored while the
     * reach display is off. The core checks the range.
     */
    public static void reach(HengstCore core, double eyeX, double eyeY, double eyeZ, double hitX, double hitY,
            double hitZ) {
        lastReach = -1.0;
        if (!LegacyTweaks.active(ReachModule.NUMBER, core)) {
            return;
        }
        try {
            double dx = hitX - eyeX;
            double dy = hitY - eyeY;
            double dz = hitZ - eyeZ;
            double d = Math.sqrt(dx * dx + dy * dy + dz * dz);
            lastReach = d;
            core.onReach(d);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
    }

    /** The distance the last call of {@link #reach} measured, -1 if it measured none (for the tests). */
    static double lastReachForTest() {
        return lastReach;
    }

    // ----- 41 toggle sprint -----

    /**
     * Start of a client tick, before the tick reads the keyboard queue and before the player reads its keys
     * ({@code ClientPlayerEntity.tickMovement} reads the sprint key, {@code KeyboardInput.tick} the sneak key).
     */
    private static void onStartTick(MinecraftClient mc) {
        if (!HengstLegacyMod.ENABLED || mc.options == null) {
            return;
        }
        try {
            keys(HengstLegacyMod.core(), mc.options.sprintKey, mc.options.sneakKey, WRITER);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
    }

    /** Writes the field behind {@code KeyBinding.isPressed()} (through the accessor mixin). */
    private static void writeDown(KeyBinding binding, boolean down) {
        ((KeyBindingAccessor) binding).hengst$setPressed(down);
    }

    /** How a key's pressed state is written; the accessor in the game, a recorder in the tests. */
    interface DownWriter {
        void write(KeyBinding binding, boolean down);
    }

    /** 41: holds or releases the game's sprint and sneak keys as the core says. */
    static void keys(HengstCore core, KeyBinding sprint, KeyBinding sneak, DownWriter writer) {
        boolean on = LegacyTweaks.active(ToggleSprintModule.NUMBER, core);
        SPRINT.apply(on && core.forceSprintKey(), sprint, writer);
        SNEAK.apply(on && core.forceSneakKey(), sneak, writer);
    }

    /**
     * One forced key. While forced, the key is written down every tick (a key event in between may have set it up). On
     * the tick forcing ends it is written up once; a key the player still holds by hand comes back down with its next
     * key event. A key never forced is never touched.
     */
    static final class KeyHold {
        private boolean forcing;

        void apply(boolean force, KeyBinding binding, DownWriter writer) {
            if (force) {
                forcing = true;
                writer.write(binding, true);
            } else if (forcing) {
                forcing = false;
                writer.write(binding, false);
            }
        }

        boolean forcing() {
            return forcing;
        }
    }

    // ----- 27 hit colour -----

    /**
     * 27: one component of the hurt tint {@code LivingEntityRenderer} puts into its texture-environment colour (red,
     * green, blue, then the blend factor); {@code vanilla} while inactive. Index 0 to 3.
     */
    public static float hurtTint(HengstCore core, int index, float vanilla) {
        if (!LegacyTweaks.active(HitColorTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            HitColorTweak t = core.hitColorTweak();
            switch (index) {
                case 0:
                    return t.red();
                case 1:
                    return t.green();
                case 2:
                    return t.blue();
                default:
                    return t.alpha();
            }
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    // ----- 30 old animations -----

    /**
     * 30: the swing progress the blocking pose is drawn with. The game passes 0 (the sword stays still while blocking);
     * with block_hit on, the player's current swing, as 1.7 drew it. {@code vanilla} while inactive.
     */
    public static float blockSwing(HengstCore core, float vanilla, float swing) {
        if (!LegacyTweaks.active(OldAnimationsTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.oldAnimationsTweak().swingWhileBlocking() ? swing : vanilla;
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }
}
