package io.github.clemensjl.hengst.mod.legacy.mixin;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.CrosshairTweak;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyTweaks;
import net.minecraft.client.gui.hud.InGameHud;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Slice;

/**
 * 26: the crosshair. Read in the mapped 1.8.9 sources and checked with javap: {@code InGameHud.render(F)V} draws it
 * with {@code if (this.showCrosshair()) { blendFuncSeparate(775, 769, 1, 0); enableAlphaTest();
 * this.drawTexture(i / 2 - 7, j / 2 - 7, 0, 0, 16, 16); }}, the first {@code drawTexture(IIIIII)V} (owner InGameHud)
 * after the only {@code showCrosshair()Z} call. The condition wraps that call, so the core draws exactly where vanilla
 * would ({@code showCrosshair} has no perspective check on 1.8.9: the crosshair also shows in third person, as in
 * vanilla).
 *
 * <p>Chosen over redirecting {@code showCrosshair()}: crosshair mods commonly target that method, and the condition
 * keeps vanilla's own decision. While the tweak is off the handler returns true after one field and one volatile read.
 */
@Mixin(InGameHud.class)
abstract class CrosshairMixin {
    @WrapWithCondition(method = "render(F)V",
            slice = @Slice(from = @At(value = "INVOKE",
                    target = "Lnet/minecraft/client/gui/hud/InGameHud;showCrosshair()Z")),
            at = @At(value = "INVOKE", target = "Lnet/minecraft/client/gui/hud/InGameHud;drawTexture(IIIIII)V",
                    ordinal = 0),
            require = 1)
    private boolean hengst$crosshair(InGameHud hud, int x, int y, int u, int v, int width, int height) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(CrosshairTweak.NUMBER)) {
            return true;
        }
        return LegacyTweaks.drawVanillaCrosshair(HengstLegacyMod.core());
    }
}
