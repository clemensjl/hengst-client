package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.common.chat.AutoTextFeature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyChat;
import net.minecraft.client.network.ClientPlayNetworkHandler;
import net.minecraft.network.packet.s2c.play.ChatMessageS2CPacket;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 46: chat lines from the server for AutoGG. Read in the mapped 1.8.9 classes (javap):
 * {@code ClientPlayNetworkHandler.onChatMessage} first moves to the client thread ({@code forceMainThread}), then shows
 * type 2 in the action bar and every other line with {@code ChatHud.addMessage(Text)}, its only call of that method.
 * The handler runs right before that call: on the client thread, never for action bar text, only for lines the
 * server sent (not for the client's own messages). The line is only compared, never stored or sent.
 */
@Mixin(ClientPlayNetworkHandler.class)
abstract class ClientPlayNetworkHandlerMixin {
    @Inject(method = "onChatMessage", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/gui/hud/ChatHud;addMessage(Lnet/minecraft/text/Text;)V"), require = 1)
    private void hengst$serverLine(ChatMessageS2CPacket packet, CallbackInfo ci) {
        if (HengstLegacyMod.ENABLED && FeatureState.on(AutoTextFeature.NUMBER)) {
            LegacyChat.onServerLine(HengstLegacyMod.core(), packet.getMessage());
        }
    }
}
