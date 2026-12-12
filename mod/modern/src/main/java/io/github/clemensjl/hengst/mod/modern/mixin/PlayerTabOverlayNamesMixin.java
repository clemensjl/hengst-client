package io.github.clemensjl.hengst.mod.modern.mixin;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import io.github.clemensjl.hengst.mod.common.chat.NickHiderTweak;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernChat;
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

/**
 * 47: the nick on the own entry of the player list. {@code PlayerTabOverlay.getNameForDisplay(PlayerInfo)} (public on
 * both nodes) gives the shown name of an entry (team prefix, display name from the server). The own entry is the one
 * whose profile UUID is the session's. A separate class from {@code PlayerTabOverlayMixin} (19), so the two features
 * stay apart. A return-value modifier, not a cancellable inject: no callback object per call.
 */
@Mixin(PlayerTabOverlay.class)
abstract class PlayerTabOverlayNamesMixin {
    @ModifyReturnValue(method = "getNameForDisplay", at = @At("RETURN"), require = 1)
    private Component hengst$nick(Component shown, PlayerInfo info) {
        if (!HengstModernMod.ENABLED || !FeatureState.on(NickHiderTweak.NUMBER)) {
            return shown;
        }
        return ModernChat.onTabName(info, shown);
    }
}
