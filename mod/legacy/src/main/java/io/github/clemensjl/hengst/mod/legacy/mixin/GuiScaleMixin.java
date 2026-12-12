package io.github.clemensjl.hengst.mod.legacy.mixin;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyRender;
import net.minecraft.client.util.Window;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

/**
 * 48 GUI scale, 1.8.9: every {@code Window} (the game builds one wherever it needs the scaled size) computes its scale
 * factor from {@code options.guiScale} read once in its constructor. That read becomes the mod's value; the option
 * keeps the player's.
 */
@Mixin(Window.class)
abstract class GuiScaleMixin {
    @ModifyExpressionValue(method = "<init>", at = @At(value = "FIELD",
            target = "Lnet/minecraft/client/option/GameOptions;guiScale:I"), require = 1)
    private int hengst$guiScale(int vanilla) {
        if (!HengstLegacyMod.ENABLED) {
            return vanilla;
        }
        return LegacyRender.guiScale(HengstLegacyMod.core(), vanilla);
    }
}
