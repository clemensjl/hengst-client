package io.github.clemensjl.hengst.mod.modern.mixin;

import io.github.clemensjl.hengst.mod.common.chat.NickHiderTweak;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernChat;
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * 47: the nick on the own entry of the player list. {@code PlayerTabOverlay.getNameForDisplay(PlayerInfo)} (public on
 * both nodes) gives the shown name of an entry (team prefix, display name from the server). The own entry is the one
 * whose profile UUID is the session's. A separate class from {@code PlayerTabOverlayMixin} (19), so the two features
 * stay apart.
 */
@Mixin(PlayerTabOverlay.class)
abstract class PlayerTabOverlayNamesMixin {
    @Inject(method = "getNameForDisplay", at = @At("RETURN"), cancellable = true, require = 1)
    private void hengst$nick(PlayerInfo info, CallbackInfoReturnable<Component> cir) {
        if (!HengstModernMod.ENABLED || !FeatureState.on(NickHiderTweak.NUMBER)) {
            return;
        }
        Component shown = cir.getReturnValue();
        Component out = ModernChat.onTabName(info, shown);
        if (out != shown) {
            cir.setReturnValue(out);
        }
    }
}
