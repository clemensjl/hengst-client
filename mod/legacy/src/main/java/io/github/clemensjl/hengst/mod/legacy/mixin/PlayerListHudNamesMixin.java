package io.github.clemensjl.hengst.mod.legacy.mixin;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import io.github.clemensjl.hengst.mod.common.chat.NickHiderTweak;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyChat;
import net.minecraft.client.gui.hud.PlayerListHud;
import net.minecraft.client.network.PlayerListEntry;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

/**
 * 47: the nick on the own entry of the 1.8.9 player list. {@code PlayerListHud.getPlayerName(PlayerListEntry)}
 * (public, javap) gives the shown name of an entry as a formatted string (team prefix, display name from the server).
 * The own entry is the one whose profile UUID is the own player's. A separate class from {@code PlayerListHudMixin}
 * (19), so the two features stay apart. A return-value modifier, not a cancellable inject: no callback object per call.
 */
@Mixin(PlayerListHud.class)
abstract class PlayerListHudNamesMixin {
    @ModifyReturnValue(method = "getPlayerName", at = @At("RETURN"), require = 1)
    private String hengst$nick(String shown, PlayerListEntry entry) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(NickHiderTweak.NUMBER)) {
            return shown;
        }
        return LegacyChat.onTabName(entry, shown);
    }
}
