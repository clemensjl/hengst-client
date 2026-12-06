package io.github.clemensjl.hengst.mod.legacy.mixin;

import com.llamalad7.mixinextras.injector.wrapoperation.Operation;
import com.llamalad7.mixinextras.injector.wrapoperation.WrapOperation;
import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyRender;
import net.minecraft.client.render.entity.feature.ArmorFeatureRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

/**
 * 40 glint colour, armour on 1.8.9: {@code ArmorFeatureRenderer.renderGlint} sets the tint with its second
 * {@code GlStateManager.color} call, {@code (0.5, 0.25, 0.8) * 0.76}, inside the loop over both glint layers (the first
 * call is a grey 0.5 that the loop overwrites). Each channel is scaled to the chosen colour.
 */
@Mixin(ArmorFeatureRenderer.class)
abstract class ArmorGlintMixin {
    @WrapOperation(method = "renderGlint", at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/platform/GlStateManager;color(FFFF)V", ordinal = 1), require = 1)
    private void hengst$glintColour(float r, float g, float b, float a, Operation<Void> original) {
        if (!HengstLegacyMod.ENABLED) {
            original.call(r, g, b, a);
            return;
        }
        HengstCore core = HengstLegacyMod.core();
        original.call(r * LegacyRender.armorGlintFactor(core, 0), g * LegacyRender.armorGlintFactor(core, 1),
                b * LegacyRender.armorGlintFactor(core, 2), a);
    }
}
