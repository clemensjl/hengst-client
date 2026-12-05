package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.TabPingTweak;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyTweaks;
import net.minecraft.client.gui.hud.PlayerListHud;
import net.minecraft.client.network.PlayerListEntry;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Constant;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyConstant;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 19: the latency as a number in the player list. Read in the mapped 1.8.9 sources and checked with javap:
 * {@code PlayerListHud.renderLatencyIcon(int width, int x, int y, PlayerListEntry)V} sets the colour, binds the icons
 * texture and draws the 10 x 8 icon at {@code x + width - 11}; {@code render(int, Scoreboard, ScoreboardObjective)V}
 * reserves {@code + 13} pixels per slot for it ({@code Math.min(k * ((bl ? 9 : 0) + i + n + 13), width - 50) / k}),
 * the only 13 in that method. The number is drawn with {@code drawWithShadow}, as the list draws the names right
 * before, so the GL state afterwards is the one the list already works with.
 *
 * <p>While the tweak is off both handlers return after one field and one volatile read.
 */
@Mixin(PlayerListHud.class)
abstract class PlayerListHudMixin {
    @Inject(method = "renderLatencyIcon", at = @At("HEAD"), cancellable = true, require = 1)
    private void hengst$pingNumber(int width, int x, int y, PlayerListEntry entry, CallbackInfo ci) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(TabPingTweak.NUMBER)) {
            return;
        }
        if (LegacyTweaks.drawPingNumber(HengstLegacyMod.core(), width, x, y, entry.getLatency())) {
            ci.cancel();
        }
    }

    @ModifyConstant(method = "render", constant = @Constant(intValue = 13), require = 1, allow = 1)
    private int hengst$pingColumn(int vanilla) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(TabPingTweak.NUMBER)) {
            return vanilla;
        }
        return LegacyTweaks.pingColumn(HengstLegacyMod.core(), vanilla);
    }
}
