package io.github.clemensjl.hengst.mod.modern.mixin;

import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import net.minecraft.client.renderer.GameRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Once per rendered frame: Minecraft.renderFrame calls GameRenderer.render() exactly once for every frame it draws,
 * with or without a world, under F1 and with screens open. No Fabric API event fits: the HUD element stops under
 * F1 and without a world, LevelRenderEvents need a world, screen events need a screen.
 *
 * <p>Target per node: 26.3 {@code GameRenderer.render()}, single caller {@code Minecraft.renderFrame(boolean)};
 * 1.21.11 {@code GameRenderer.render(DeltaTracker, boolean)}, single caller {@code Minecraft.runTick(boolean)}
 * (guarded only by the debug field {@code noRender}, which vanilla never sets). Both callers count the vanilla FPS
 * with {@code this.frames++} a few lines later. If a game update reshapes the target, the fallback with the same
 * meaning is that {@code frames++} site (an {@code @At("FIELD", opcode = PUTFIELD)} on {@code Minecraft.frames} in
 * the render-frame method).
 */
@Mixin(GameRenderer.class)
abstract class GameRendererMixin {
    //? if >=26.1 {
    @Inject(method = "render()V", at = @At("HEAD"), require = 1)
    //?} else {
    /*@Inject(method = "render(Lnet/minecraft/client/DeltaTracker;Z)V", at = @At("HEAD"), require = 1)
    *///?}
    private void hengst$onFrame(CallbackInfo ci) {
        if (!HengstModernMod.ENABLED) {
            return;
        }
        HengstModernMod.onFrame();
    }

    //? if <26.1 {
    /*// 23 zoom, 1.21.11: the world FOV only (useFovSetting; the hand is drawn with it false).
    @com.llamalad7.mixinextras.injector.ModifyReturnValue(method = "getFov", at = @At("RETURN"), require = 1)
    private float hengst$worldFov(float vanilla,
            @com.llamalad7.mixinextras.sugar.Local(argsOnly = true) boolean useFovSetting) {
        if (!HengstModernMod.ENABLED || !useFovSetting) {
            return vanilla;
        }
        return io.github.clemensjl.hengst.mod.modern.ModernCamera.worldFov(HengstModernMod.core(), vanilla);
    }

    // 39 static FOV, 1.21.11: the player's FOV modifier in tickFov; the spyglass keeps its zoom.
    @com.llamalad7.mixinextras.injector.ModifyExpressionValue(method = "tickFov", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/player/AbstractClientPlayer;getFieldOfViewModifier(ZF)F"), require = 1)
    private float hengst$fovModifier(float vanilla) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        net.minecraft.client.player.LocalPlayer player = net.minecraft.client.Minecraft.getInstance().player;
        return io.github.clemensjl.hengst.mod.modern.ModernCamera.fovModifier(HengstModernMod.core(), vanilla,
                player != null && player.isScoping());
    }
    *///?}
}
