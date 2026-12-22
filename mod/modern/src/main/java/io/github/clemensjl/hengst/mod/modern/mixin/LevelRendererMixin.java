package io.github.clemensjl.hengst.mod.modern.mixin;

import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernWorld;
import net.minecraft.client.renderer.LevelRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;

/**
 * 29 block outline: the colour argument of the second hit outline call, the main line (the first draws the dark backing
 * line of the high-contrast option). 26.3 {@code submitBlockOutline} → {@code submitHitOutline(PoseStack,
 * SubmitNodeCollector, RenderType, BlockOutlineRenderState, int colour, float, boolean)}; 1.21.11
 * {@code renderBlockOutline} → {@code renderHitOutline(PoseStack, VertexConsumer, double, double, double,
 * BlockOutlineRenderState, int colour, float)}. Both read with javap.
 */
@Mixin(LevelRenderer.class)
abstract class LevelRendererMixin {
    //? if >=26.1 {
    private static final String METHOD = "submitBlockOutline";
    private static final String TARGET = "Lnet/minecraft/client/renderer/LevelRenderer;submitHitOutline(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;Lnet/minecraft/client/renderer/rendertype/RenderType;Lnet/minecraft/client/renderer/state/level/BlockOutlineRenderState;IFZ)V";
    private static final int COLOUR = 4;
    //?} else {
    /*private static final String METHOD = "renderBlockOutline";
    private static final String TARGET = "Lnet/minecraft/client/renderer/LevelRenderer;renderHitOutline(Lcom/mojang/blaze3d/vertex/PoseStack;Lcom/mojang/blaze3d/vertex/VertexConsumer;DDDLnet/minecraft/client/renderer/state/BlockOutlineRenderState;IF)V";
    private static final int COLOUR = 6;
    *///?}

    @ModifyArg(method = METHOD, at = @At(value = "INVOKE", target = TARGET, ordinal = 1), index = COLOUR, require = 1)
    private int hengst$outlineColour(int vanilla) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        return ModernWorld.outlineColor(HengstModernMod.core(), vanilla);
    }
}
