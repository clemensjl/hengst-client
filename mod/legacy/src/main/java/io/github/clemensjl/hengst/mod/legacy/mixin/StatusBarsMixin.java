package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.SaturationTweak;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyTweaks;
import net.minecraft.client.gui.hud.InGameHud;
import net.minecraft.client.util.Window;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 20: saturation next to the hunger bar. Read in the mapped 1.8.9 sources and checked with javap:
 * {@code InGameHud.render(F)V} calls {@code renderStatusBars(Window)V} only while
 * {@code interactionManager.hasStatusBars()}; that method draws the hunger row only while the player rides nothing
 * ({@code playerEntity.vehicle == null}, any vehicle, a boat too), else a ridden living entity's health. Two returns
 * in the bytecode, at most one runs. The core decides with the GameView ({@code foodLevel() < 0} where no hunger row
 * is drawn) and draws nothing there.
 *
 * <p>While the tweak is off the handler returns after one field and one volatile read.
 */
@Mixin(InGameHud.class)
abstract class StatusBarsMixin {
    @Inject(method = "renderStatusBars", at = @At("RETURN"), require = 1)
    private void hengst$saturation(Window window, CallbackInfo ci) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(SaturationTweak.NUMBER)) {
            return;
        }
        LegacyTweaks.saturation(HengstLegacyMod.core());
    }
}
