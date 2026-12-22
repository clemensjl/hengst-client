package io.github.clemensjl.hengst.mod.modern.mixin;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.llamalad7.mixinextras.sugar.Local;
import com.mojang.blaze3d.vertex.PoseStack;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernWorld;
import net.minecraft.client.renderer.entity.ItemEntityRenderer;
import net.minecraft.client.renderer.entity.state.ItemEntityRenderState;
import net.minecraft.world.phys.AABB;
import org.joml.Quaternionf;
import org.joml.Quaternionfc;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;
//? if >=26.1 {
import com.mojang.math.Axis;
//?}

/**
 * 31 item physics, in {@code ItemEntityRenderer.submit} (both versions, read with javap): the bob is
 * {@code Mth.sin(D)F * 0.1 + 0.1} lifted by {@code translate(FFF)} (the method's only translate), the spin is
 * {@code ItemEntity.getSpin(FF)F} applied by {@code mulPose(Quaternionfc)} (1.21.11) or {@code rotate(Axis, F)}
 * (26.3). Resting items get the bob's lowest point and their own fixed angle; a flat item (no block light, so no 3D
 * model) is turned flat after the spin and lifted by its thickness instead of the game's offset. Nothing allocates:
 * the flat turn is one shared quaternion.
 */
@Mixin(ItemEntityRenderer.class)
abstract class ItemEntityRendererMixin {
    @Unique
    private static final Quaternionfc FLAT = new Quaternionf().rotationX((float) (Math.PI / 2.0));

    @ModifyExpressionValue(method = "submit", at = @At(value = "INVOKE", target = "Lnet/minecraft/util/Mth;sin(D)F"),
            require = 1)
    private float hengst$bob(float vanilla) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        return ModernWorld.bobSin(HengstModernMod.core(), vanilla);
    }

    @ModifyExpressionValue(method = "submit", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/world/entity/item/ItemEntity;getSpin(FF)F"), require = 1)
    private float hengst$spin(float vanilla, @Local(argsOnly = true) ItemEntityRenderState state) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        return ModernWorld.itemSpin(HengstModernMod.core(), vanilla, state.bobOffset);
    }

    @ModifyArg(method = "submit", at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/vertex/PoseStack;translate(FFF)V", ordinal = 0), index = 1, require = 1)
    private float hengst$lift(float vanilla, @Local(argsOnly = true) ItemEntityRenderState state,
            @Local AABB box) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        return ModernWorld.itemHeight(HengstModernMod.core(), vanilla, state.item.usesBlockLight(), box.minZ,
                box.maxZ);
    }

    //? if >=26.1 {
    @WrapWithCondition(method = "submit", at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/vertex/PoseStack;rotate(Lcom/mojang/math/Axis;F)V"), require = 1)
    private boolean hengst$layFlat(PoseStack stack, Axis axis, float angle,
            @Local(argsOnly = true) ItemEntityRenderState state) {
        if (!HengstModernMod.ENABLED || !ModernWorld.itemFlat(HengstModernMod.core(), state.item.usesBlockLight())) {
            return true;
        }
        stack.rotate(axis, angle);
        stack.rotate(FLAT);
        return false;
    }
    //?} else {
    /*@WrapWithCondition(method = "submit", at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/vertex/PoseStack;mulPose(Lorg/joml/Quaternionfc;)V"), require = 1)
    private boolean hengst$layFlat(PoseStack stack, Quaternionfc spin,
            @Local(argsOnly = true) ItemEntityRenderState state) {
        if (!HengstModernMod.ENABLED || !ModernWorld.itemFlat(HengstModernMod.core(), state.item.usesBlockLight())) {
            return true;
        }
        stack.mulPose(spin);
        stack.mulPose(FLAT);
        return false;
    }
    *///?}
}
