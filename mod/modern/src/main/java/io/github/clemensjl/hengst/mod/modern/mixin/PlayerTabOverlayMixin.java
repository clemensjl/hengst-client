package io.github.clemensjl.hengst.mod.modern.mixin;

import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.TabPingTweak;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernTweaks;
//? if >=26.1 {
import net.minecraft.client.gui.GuiGraphicsExtractor;
//?} else {
/*import net.minecraft.client.gui.GuiGraphics;
*///?}
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.multiplayer.PlayerInfo;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Constant;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyConstant;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 19: the latency as a number instead of the signal bars in the player list. Read in the mapped sources of the build:
 * 26.3 {@code PlayerTabOverlay.extractPingIcon(graphics, slotWidth, x, y, info)} and 1.21.11 {@code renderPingIcon} with
 * the same parameters pick a sprite from {@code info.getLatency()} and draw it 10 x 8 at {@code x + slotWidth - 11};
 * the list method ({@code extractRenderState}/{@code render}) reserves {@code + 13} pixels per slot for it in the only
 * 13 of the method ({@code Math.min(cols * (head + nameWidth + scoreWidth + 13), screenWidth - 50) / cols}).
 * While the tweak is off both handlers return after one field and one volatile read and change nothing.
 *
 * <p>Compatibility: a mod that also cancels or replaces the ping icon (ping display mods) competes for the same
 * method; whichever handler cancels first wins.
 */
@Mixin(PlayerTabOverlay.class)
abstract class PlayerTabOverlayMixin {
    //? if >=26.1 {
    @Inject(method = "extractPingIcon", at = @At("HEAD"), cancellable = true, require = 1)
    private void hengst$pingNumber(GuiGraphicsExtractor graphics, int slotWidth, int x, int y, PlayerInfo info,
            CallbackInfo ci) {
    //?} else {
    /*@Inject(method = "renderPingIcon", at = @At("HEAD"), cancellable = true, require = 1)
    private void hengst$pingNumber(GuiGraphics graphics, int slotWidth, int x, int y, PlayerInfo info,
            CallbackInfo ci) {
    *///?}
        if (!HengstModernMod.ENABLED || !FeatureState.on(TabPingTweak.NUMBER)) {
            return;
        }
        if (ModernTweaks.drawPingNumber(HengstModernMod.core(), graphics, slotWidth, x, y, info.getLatency())) {
            ci.cancel();
        }
    }

    //? if >=26.1 {
    @ModifyConstant(method = "extractRenderState", constant = @Constant(intValue = 13), require = 1, allow = 1)
    //?} else {
    /*@ModifyConstant(method = "render", constant = @Constant(intValue = 13), require = 1, allow = 1)
    *///?}
    private int hengst$pingColumn(int vanilla) {
        if (!HengstModernMod.ENABLED || !FeatureState.on(TabPingTweak.NUMBER)) {
            return vanilla;
        }
        return ModernTweaks.pingColumn(HengstModernMod.core(), vanilla);
    }
}
