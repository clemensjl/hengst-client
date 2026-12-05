package io.github.clemensjl.hengst.mod.modern.mixin;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.llamalad7.mixinextras.sugar.Local;
import com.mojang.blaze3d.vertex.PoseStack;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.OverlaysTweak;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernTweaks;
//? if <26.1 {
/*import net.minecraft.client.renderer.MultiBufferSource;
*///?}
import net.minecraft.client.renderer.ScreenEffectRenderer;
//? if >=26.1 {
import net.minecraft.client.renderer.SubmitNodeCollector;
//?}
import net.minecraft.client.renderer.texture.TextureAtlasSprite;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 38: the burning player's screen fire lower or, with fire resistance, hidden. Read in the mapped sources of the build:
 * 26.3 {@code ScreenEffectRenderer.submit(...)} calls {@code submitFire(poseStack, collector, sprite)} once when the
 * player renders on fire in first person (not as a spectator); 1.21.11 {@code renderScreenEffect(...)} calls
 * {@code renderFire(poseStack, bufferSource, sprite)} under the same conditions. In both the pose stack is a fresh local
 * ({@code new PoseStack()}) that later also positions the item activation animation, so the offset is pushed right
 * before the fire call and popped right after it (26.3 copies the pose at submit time, {@code poseStack.last().copy()}
 * in {@code SubmitNodeCollection.submitCustomGeometry}). The fire quads are unit quads, so a translation of
 * {@code -fireOffset} moves them down by that fraction of their height.
 *
 * <p>While the tweak is off each handler returns after one field and one volatile read, and the game's call runs with
 * its own pose.
 */
@Mixin(ScreenEffectRenderer.class)
abstract class ScreenEffectRendererMixin {
    /** Whether the fire call of this frame runs in a pose this mixin pushed. Render thread only. */
    @Unique
    private static boolean hengst$firePushed;

    //? if >=26.1 {
    @Inject(method = "submit", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/renderer/ScreenEffectRenderer;submitFire(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;Lnet/minecraft/client/renderer/texture/TextureAtlasSprite;)V"),
            require = 1)
    //?} else {
    /*@Inject(method = "renderScreenEffect", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/renderer/ScreenEffectRenderer;renderFire(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/MultiBufferSource;Lnet/minecraft/client/renderer/texture/TextureAtlasSprite;)V"),
            require = 1)
    *///?}
    private void hengst$beforeFire(CallbackInfo ci, @Local PoseStack poseStack) {
        if (!HengstModernMod.ENABLED || !FeatureState.on(OverlaysTweak.NUMBER)) {
            return;
        }
        float offset = ModernTweaks.fireOffset(HengstModernMod.core());
        if (offset > 0f) {
            poseStack.pushPose();
            poseStack.translate(0f, -offset, 0f);
            hengst$firePushed = true;
        }
    }

    //? if >=26.1 {
    @Inject(method = "submit", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/renderer/ScreenEffectRenderer;submitFire(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;Lnet/minecraft/client/renderer/texture/TextureAtlasSprite;)V",
            shift = At.Shift.AFTER), require = 1)
    //?} else {
    /*@Inject(method = "renderScreenEffect", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/renderer/ScreenEffectRenderer;renderFire(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/MultiBufferSource;Lnet/minecraft/client/renderer/texture/TextureAtlasSprite;)V",
            shift = At.Shift.AFTER), require = 1)
    *///?}
    private void hengst$afterFire(CallbackInfo ci, @Local PoseStack poseStack) {
        if (hengst$firePushed) {
            hengst$firePushed = false;
            poseStack.popPose();
        }
    }

    //? if >=26.1 {
    @WrapWithCondition(method = "submit", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/renderer/ScreenEffectRenderer;submitFire(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;Lnet/minecraft/client/renderer/texture/TextureAtlasSprite;)V"),
            require = 1)
    private boolean hengst$fire(PoseStack poseStack, SubmitNodeCollector collector, TextureAtlasSprite sprite) {
    //?} else {
    /*@WrapWithCondition(method = "renderScreenEffect", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/renderer/ScreenEffectRenderer;renderFire(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/MultiBufferSource;Lnet/minecraft/client/renderer/texture/TextureAtlasSprite;)V"),
            require = 1)
    private boolean hengst$fire(PoseStack poseStack, MultiBufferSource buffers, TextureAtlasSprite sprite) {
    *///?}
        if (!HengstModernMod.ENABLED || !FeatureState.on(OverlaysTweak.NUMBER)) {
            return true;
        }
        return ModernTweaks.drawFire(HengstModernMod.core());
    }
}
