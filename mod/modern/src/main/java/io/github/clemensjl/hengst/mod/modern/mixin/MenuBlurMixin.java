package io.github.clemensjl.hengst.mod.modern.mixin;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernRender;
import net.minecraft.client.Options;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

/**
 * 48 menu blur: every reader of the blur radius goes through {@code Options.getMenuBackgroundBlurriness()} (26.3:
 * {@code Screen} and {@code GameRenderer.extractOptions}; 1.21.11: {@code Screen} and {@code GameRenderer}). The
 * option itself, and so the options file, keeps the player's value.
 */
@Mixin(Options.class)
abstract class MenuBlurMixin {
    @ModifyReturnValue(method = "getMenuBackgroundBlurriness", at = @At("RETURN"), require = 1)
    private int hengst$menuBlur(int vanilla) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        return ModernRender.menuBlur(HengstModernMod.core(), vanilla);
    }
}
