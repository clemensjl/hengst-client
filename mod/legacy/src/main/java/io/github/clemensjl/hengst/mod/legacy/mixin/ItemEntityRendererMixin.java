package io.github.clemensjl.hengst.mod.legacy.mixin;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.llamalad7.mixinextras.sugar.Local;
import com.mojang.blaze3d.platform.GlStateManager;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyWorld;
import net.minecraft.client.render.entity.ItemEntityRenderer;
import net.minecraft.client.render.model.BakedModel;
import net.minecraft.entity.ItemEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;

/**
 * 31 item physics, 1.8.9 ({@code ItemEntityRenderer.method_10221}, the placement before the model is drawn, verified
 * with javap): no bob (the sine at its lowest point), a fixed turn per item instead of the spin, and a flat item
 * (a model without depth) turned to lie on the ground just above its position, its copies stacked upwards. Blocks
 * keep standing. None of these allocates.
 */
@Mixin(ItemEntityRenderer.class)
abstract class ItemEntityRendererMixin {
    private static final String PLACE = "method_10221";
    private static final String TRANSLATE = "Lcom/mojang/blaze3d/platform/GlStateManager;translate(FFF)V";

    @ModifyExpressionValue(method = PLACE, at = @At(value = "INVOKE",
            target = "Lnet/minecraft/util/math/MathHelper;sin(F)F"), require = 1)
    private float hengst$bob(float vanilla) {
        return HengstLegacyMod.ENABLED ? LegacyWorld.bobSin(HengstLegacyMod.core(), vanilla) : vanilla;
    }

    @ModifyArg(method = PLACE, at = @At(value = "INVOKE", target = TRANSLATE, ordinal = 0), index = 1, require = 1)
    private float hengst$lift(float vanilla, @Local(argsOnly = true, ordinal = 1) double y,
            @Local(argsOnly = true) BakedModel model) {
        if (!HengstLegacyMod.ENABLED) {
            return vanilla;
        }
        return LegacyWorld.itemLift(HengstLegacyMod.core(), vanilla, model.hasDepth(), (float) y);
    }

    @WrapWithCondition(method = PLACE, at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/platform/GlStateManager;rotate(FFFF)V"), require = 1)
    private boolean hengst$turn(float angle, float x, float y, float z, @Local(argsOnly = true) ItemEntity item,
            @Local(argsOnly = true) BakedModel model) {
        if (!HengstLegacyMod.ENABLED) {
            return true;
        }
        float turn = LegacyWorld.itemSpin(HengstLegacyMod.core(), angle, item.hoverHeight);
        boolean flat = LegacyWorld.itemFlat(HengstLegacyMod.core(), model.hasDepth());
        if (turn == angle && !flat) {
            return true;
        }
        GlStateManager.rotate(turn, x, y, z);
        if (flat) {
            // The model's z (its thickness, the axis its copies are spread along) becomes the vertical.
            GlStateManager.rotate(-90.0F, 1.0F, 0.0F, 0.0F);
        }
        return false;
    }

    /** The copies of a flat item start at the lying one and go up, not half of them into the ground. */
    @ModifyArg(method = PLACE, at = @At(value = "INVOKE", target = TRANSLATE, ordinal = 1), index = 2, require = 1)
    private float hengst$stack(float vanilla, @Local(argsOnly = true) BakedModel model) {
        if (HengstLegacyMod.ENABLED && LegacyWorld.itemFlat(HengstLegacyMod.core(), model.hasDepth())) {
            return 0f;
        }
        return vanilla;
    }
}
