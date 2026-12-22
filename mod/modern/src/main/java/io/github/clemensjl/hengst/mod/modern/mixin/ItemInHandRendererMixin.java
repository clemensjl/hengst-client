package io.github.clemensjl.hengst.mod.modern.mixin;

import com.llamalad7.mixinextras.sugar.Local;
import com.mojang.blaze3d.vertex.PoseStack;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.OverlaysTweak;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernTweaks;
//? if >=26.1 {
import net.minecraft.client.renderer.FirstPersonHandsAndItemsRenderer;
//?} else {
/*import net.minecraft.client.renderer.ItemInHandRenderer;
*///?}
import net.minecraft.world.item.ItemStack;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 38: a shield held in first person, lower. Read in the mapped sources of the build: 26.3
 * {@code FirstPersonHandsAndItemsRenderer.submitArmWithItem(...)} and 1.21.11 {@code ItemInHandRenderer.renderArmWithItem(...)}
 * push the pose stack, apply the arm and use transforms of the hand's item (a {@code ShieldItem} gets no extra blocking
 * transform), draw the item (26.3 {@code ItemStackRenderState.submit}, 1.21.11 {@code renderItem}; once in the crossbow
 * branch, once for every other item) and pop the pose stack at the end. The translation is added right before the item
 * is drawn, in the hand's space, and ends with the game's own pop. Only items that are {@code ShieldItem}s move.
 *
 * <p>While the tweak is off the handler returns after one field and one volatile read. Third-person and other players'
 * shields are not touched.
 */
//? if >=26.1 {
@Mixin(FirstPersonHandsAndItemsRenderer.class)
//?} else {
/*@Mixin(ItemInHandRenderer.class)
*///?}
abstract class ItemInHandRendererMixin {
    //? if >=26.1 {
    @Inject(method = "submitArmWithItem", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/renderer/item/ItemStackRenderState;submit(Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;III)V"),
            require = 1)
    //?} else {
    /*@Inject(method = "renderArmWithItem", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/renderer/ItemInHandRenderer;renderItem(Lnet/minecraft/world/entity/LivingEntity;Lnet/minecraft/world/item/ItemStack;Lnet/minecraft/world/item/ItemDisplayContext;Lcom/mojang/blaze3d/vertex/PoseStack;Lnet/minecraft/client/renderer/SubmitNodeCollector;I)V"),
            require = 1)
    *///?}
    private void hengst$shield(CallbackInfo ci, @Local(argsOnly = true) ItemStack stack,
            @Local(argsOnly = true) PoseStack poseStack) {
        if (!HengstModernMod.ENABLED || !FeatureState.on(OverlaysTweak.NUMBER)) {
            return;
        }
        float offset = ModernTweaks.shieldOffset(HengstModernMod.core(), stack);
        if (offset > 0f) {
            poseStack.translate(0f, -offset, 0f);
        }
    }
}
