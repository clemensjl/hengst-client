package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyRender;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.GameRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 28 motion blur, 1.8.9: {@code GameRenderer.render(FJ)V} draws the world with its one call of
 * {@code renderWorld(FJ)V} (only while a world exists); right after it the main framebuffer holds the new world frame,
 * before the entity outline, the game's own shader effect and the HUD.
 */
@Mixin(GameRenderer.class)
abstract class MotionBlurMixin {
    @Shadow private MinecraftClient client;

    @Inject(method = "render(FJ)V", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/render/GameRenderer;renderWorld(FJ)V", shift = At.Shift.AFTER), require = 1)
    private void hengst$motionBlur(CallbackInfo ci) {
        if (!HengstLegacyMod.ENABLED) {
            return;
        }
        LegacyRender.afterWorld(client, HengstLegacyMod.core());
    }
}
