package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.OverlaysTweak;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyTweaks;
import net.minecraft.client.render.item.HeldItemRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyArg;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 38: the burning player's screen fire. Read in the mapped 1.8.9 sources and checked with javap:
 * {@code HeldItemRenderer.renderFireOverlay(F)V} (called while {@code player.isOnFire()} and not a spectator) sets its
 * GL state, then draws two unit quads, each in a pushed matrix moved by
 * {@code GlStateManager.translate(-(i * 2 - 1) * 0.24F, -0.3F, 0.0F)} (the method's only translate call), and resets
 * colour, blending, depth mask and depth function at its end. Hidden: cancelled at the head, before any state change.
 * Lowered: the translation's y argument moves down by fire_offset (in units of the quad).
 *
 * <p>While the tweak is off both handlers return after one field and one volatile read.
 */
@Mixin(HeldItemRenderer.class)
abstract class FireOverlayMixin {
    @Inject(method = "renderFireOverlay", at = @At("HEAD"), cancellable = true, require = 1)
    private void hengst$fire(float tickDelta, CallbackInfo ci) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(OverlaysTweak.NUMBER)) {
            return;
        }
        if (!LegacyTweaks.drawFire(HengstLegacyMod.core())) {
            ci.cancel();
        }
    }

    @ModifyArg(method = "renderFireOverlay",
            at = @At(value = "INVOKE", target = "Lcom/mojang/blaze3d/platform/GlStateManager;translate(FFF)V"),
            index = 1, require = 1)
    private float hengst$fireOffset(float y) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(OverlaysTweak.NUMBER)) {
            return y;
        }
        return LegacyTweaks.fireTranslateY(HengstLegacyMod.core(), y);
    }
}
