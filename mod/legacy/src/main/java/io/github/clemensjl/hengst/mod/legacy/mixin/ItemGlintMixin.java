package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyRender;
import net.minecraft.client.render.item.ItemRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.Constant;
import org.spongepowered.asm.mixin.injection.ModifyConstant;

/**
 * 40 glint colour, items on 1.8.9: {@code ItemRenderer.renderGlint(BakedModel)} draws the grey glint texture twice
 * with the tint constant -8372020 (0xFF8040CC) passed to {@code renderBakedItemModel}; both become the chosen colour.
 */
@Mixin(ItemRenderer.class)
abstract class ItemGlintMixin {
    @ModifyConstant(method = "renderGlint", constant = @Constant(intValue = -8372020), require = 1)
    private int hengst$glintColour(int vanilla) {
        if (!HengstLegacyMod.ENABLED) {
            return vanilla;
        }
        return LegacyRender.itemGlint(HengstLegacyMod.core(), vanilla);
    }
}
