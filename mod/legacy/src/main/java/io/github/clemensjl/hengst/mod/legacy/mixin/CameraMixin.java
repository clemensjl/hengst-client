package io.github.clemensjl.hengst.mod.legacy.mixin;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.llamalad7.mixinextras.sugar.Local;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyCamera;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.GameRenderer;
import net.minecraft.entity.player.ClientPlayerEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

/**
 * The camera features of M4 on 1.8.9, all in {@code GameRenderer} (verified with javap on the Yarn jar):
 * <ul>
 *   <li>23 and 24: the player's turn from the mouse, the two {@code ClientPlayerEntity.increaseTransforms(FF)V} calls
 *       in {@code render(FJ)V} (smooth camera and normal), go through {@link LegacyCamera#turn}.</li>
 *   <li>24: {@code transformCamera(F)V} reads the camera entity's {@code yaw}, {@code pitch}, {@code prevYaw} and
 *       {@code prevPitch} for the third person orbit and the view rotation; the freelook angles replace every read.</li>
 *   <li>23: {@code getFov(FZ)F} with {@code true} is the world's FOV (the hand passes false).</li>
 *   <li>39: {@code updateMovementFovMultiplier()} reads the player's modifier {@code getSpeed()F}.</li>
 * </ul>
 */
@Mixin(GameRenderer.class)
abstract class CameraMixin {
    private static final String YAW = "Lnet/minecraft/entity/Entity;yaw:F";
    private static final String PITCH = "Lnet/minecraft/entity/Entity;pitch:F";
    private static final String PREV_YAW = "Lnet/minecraft/entity/Entity;prevYaw:F";
    private static final String PREV_PITCH = "Lnet/minecraft/entity/Entity;prevPitch:F";

    @WrapWithCondition(method = "render(FJ)V", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/entity/player/ClientPlayerEntity;increaseTransforms(FF)V"), require = 1)
    private boolean hengst$turn(ClientPlayerEntity player, float dx, float dy) {
        if (!HengstLegacyMod.ENABLED) {
            return true;
        }
        LegacyCamera.turn(HengstLegacyMod.core(), dx, dy, LegacyCamera.PLAYER);
        return false;
    }

    @ModifyExpressionValue(method = "transformCamera", at = @At(value = "FIELD", target = YAW), require = 1)
    private float hengst$yaw(float vanilla) {
        return yaw(vanilla);
    }

    @ModifyExpressionValue(method = "transformCamera", at = @At(value = "FIELD", target = PREV_YAW), require = 1)
    private float hengst$prevYaw(float vanilla) {
        return yaw(vanilla);
    }

    @ModifyExpressionValue(method = "transformCamera", at = @At(value = "FIELD", target = PITCH), require = 1)
    private float hengst$pitch(float vanilla) {
        return pitch(vanilla);
    }

    @ModifyExpressionValue(method = "transformCamera", at = @At(value = "FIELD", target = PREV_PITCH), require = 1)
    private float hengst$prevPitch(float vanilla) {
        return pitch(vanilla);
    }

    private static float yaw(float vanilla) {
        if (!HengstLegacyMod.ENABLED) {
            return vanilla;
        }
        return LegacyCamera.cameraYaw(HengstLegacyMod.core(), LegacyCamera.playerCamera(MinecraftClient.getInstance()),
                vanilla);
    }

    private static float pitch(float vanilla) {
        if (!HengstLegacyMod.ENABLED) {
            return vanilla;
        }
        return LegacyCamera.cameraPitch(HengstLegacyMod.core(),
                LegacyCamera.playerCamera(MinecraftClient.getInstance()), vanilla);
    }

    @ModifyReturnValue(method = "getFov", at = @At("RETURN"), require = 1)
    private float hengst$worldFov(float vanilla, @Local(argsOnly = true) boolean useFovSetting) {
        if (!HengstLegacyMod.ENABLED || !useFovSetting) {
            return vanilla;
        }
        return LegacyCamera.worldFov(HengstLegacyMod.core(), vanilla);
    }

    @ModifyExpressionValue(method = "updateMovementFovMultiplier", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/network/AbstractClientPlayerEntity;getSpeed()F"), require = 1)
    private float hengst$fovModifier(float vanilla) {
        if (!HengstLegacyMod.ENABLED) {
            return vanilla;
        }
        return LegacyCamera.fovModifier(HengstLegacyMod.core(), vanilla);
    }
}
