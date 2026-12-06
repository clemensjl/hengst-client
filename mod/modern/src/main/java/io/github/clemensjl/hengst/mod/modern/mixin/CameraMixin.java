package io.github.clemensjl.hengst.mod.modern.mixin;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernCamera;
import net.minecraft.client.Camera;
import net.minecraft.client.Minecraft;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
//? if >=26.1 {
import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import net.minecraft.client.player.LocalPlayer;
//?}

/**
 * 24 freelook: the camera takes its rotation from the camera entity's view rotation ({@code getViewYRot},
 * {@code getViewXRot}); while freelook holds the player's camera, the freelook angles replace them. All reads in the
 * method count (two each: minecart and normal path). 1.21.11 {@code Camera.setup}, 26.3 {@code Camera.alignWithEntity}.
 *
 * <p>On 26.3 the camera also owns the FOV: 23 zoom on {@code calculateFov} (the world's, not {@code calculateHudFov},
 * the hand's) and 39 static FOV on the player's modifier in {@code tickFov}. On 1.21.11 both live in GameRenderer
 * ({@link GameRendererMixin}).
 */
@Mixin(Camera.class)
abstract class CameraMixin {
    //? if >=26.1 {
    private static final String ALIGN = "alignWithEntity";
    //?} else {
    /*private static final String ALIGN = "setup";
    *///?}

    @ModifyExpressionValue(method = ALIGN, at = @At(value = "INVOKE",
            target = "Lnet/minecraft/world/entity/Entity;getViewYRot(F)F"), require = 1)
    private float hengst$yaw(float vanilla) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        return ModernCamera.cameraYaw(HengstModernMod.core(), ModernCamera.playerCamera(Minecraft.getInstance()),
                vanilla);
    }

    @ModifyExpressionValue(method = ALIGN, at = @At(value = "INVOKE",
            target = "Lnet/minecraft/world/entity/Entity;getViewXRot(F)F"), require = 1)
    private float hengst$pitch(float vanilla) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        return ModernCamera.cameraPitch(HengstModernMod.core(), ModernCamera.playerCamera(Minecraft.getInstance()),
                vanilla);
    }

    //? if >=26.1 {
    @ModifyReturnValue(method = "calculateFov", at = @At("RETURN"), require = 1)
    private float hengst$worldFov(float vanilla) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        return ModernCamera.worldFov(HengstModernMod.core(), vanilla);
    }

    @ModifyExpressionValue(method = "tickFov", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/player/AbstractClientPlayer;getFieldOfViewModifier(ZF)F"), require = 1)
    private float hengst$fovModifier(float vanilla) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        LocalPlayer player = Minecraft.getInstance().player;
        return ModernCamera.fovModifier(HengstModernMod.core(), vanilla, player != null && player.isScoping());
    }
    //?}
}
