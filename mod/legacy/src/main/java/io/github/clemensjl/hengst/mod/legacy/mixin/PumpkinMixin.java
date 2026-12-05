package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.OverlaysTweak;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyTweaks;
import net.minecraft.client.gui.hud.InGameHud;
import net.minecraft.client.util.Window;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 38: the pumpkin's view mask. Read in the mapped 1.8.9 sources and checked with javap: {@code InGameHud.render(F)V}
 * calls the private {@code renderPumpkinBlur(Window)V} in first person with a pumpkin on the head; the method draws a
 * full-screen quad of {@code textures/misc/pumpkinblur.png} and restores every state it changes (depth test and mask,
 * alpha test, colour) before it returns, so skipping it leaves the state as vanilla has it after the call.
 *
 * <p>While the tweak is off the handler returns after one field and one volatile read.
 */
@Mixin(InGameHud.class)
abstract class PumpkinMixin {
    @Inject(method = "renderPumpkinBlur", at = @At("HEAD"), cancellable = true, require = 1)
    private void hengst$pumpkin(Window window, CallbackInfo ci) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(OverlaysTweak.NUMBER)) {
            return;
        }
        if (!LegacyTweaks.drawPumpkin(HengstLegacyMod.core())) {
            ci.cancel();
        }
    }
}
