package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.OldAnimationsTweak;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyCombat;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.item.HeldItemRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyArg;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 30: the 1.7 block hit. Read in the mapped 1.8.9 sources: {@code HeldItemRenderer.renderArmHoldingItem(F)V} switches
 * on the held item's use action while the player uses it and calls {@code applyEquipAndSwingOffset(FF)V} in each case,
 * in source order NONE, EAT/DRINK, BLOCK, BOW (ordinals 0 to 3; the not-in-use call with the real swing is ordinal 4).
 * In the BLOCK case the game passes a swing of 0, so a swing started before blocking freezes; 1.7 passed the player's
 * swing there. The handler replaces argument 1 of ordinal 2 with {@code getHandSwingProgress(tickDelta)}; the tick
 * delta is kept from the method's head.
 *
 * <p>While the tweak is off the handlers return after one field and one volatile read.
 */
@Mixin(HeldItemRenderer.class)
abstract class BlockSwingMixin {
    @Unique
    private float hengst$tickDelta;

    @Inject(method = "renderArmHoldingItem", at = @At("HEAD"), require = 1)
    private void hengst$keepTickDelta(float tickDelta, CallbackInfo ci) {
        hengst$tickDelta = tickDelta;
    }

    @ModifyArg(method = "renderArmHoldingItem",
            at = @At(value = "INVOKE",
                    target = "Lnet/minecraft/client/render/item/HeldItemRenderer;applyEquipAndSwingOffset(FF)V",
                    ordinal = 2),
            index = 1, require = 1)
    private float hengst$blockSwing(float vanilla) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(OldAnimationsTweak.NUMBER)) {
            return vanilla;
        }
        MinecraftClient mc = MinecraftClient.getInstance();
        float swing = mc.player == null ? 0f : mc.player.getHandSwingProgress(hengst$tickDelta);
        return LegacyCombat.blockSwing(HengstLegacyMod.core(), vanilla, swing);
    }
}
