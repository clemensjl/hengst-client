package io.github.clemensjl.hengst.mod.modern.mixin;

import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernPlatform;
import net.minecraft.client.gui.screens.ConnectScreen;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.resolver.ServerAddress;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Server locks (spec 9.2): records the host of every connection the game starts. A transfer packet
 * ({@code ClientCommonPacketListenerImpl.handleTransfer}) calls {@code startConnecting} with the packet's host and the
 * old {@code ServerData}, so the typed address stays while the client plays on the new host; the core locks if either
 * is listed. Same signature on 1.21.11 and 26.3. Cold path (once per connection).
 */
@Mixin(ConnectScreen.class)
abstract class ConnectScreenMixin {
    @Inject(method = "startConnecting", at = @At("HEAD"), require = 1)
    private static void hengst$connect(net.minecraft.client.gui.screens.Screen parent,
            net.minecraft.client.Minecraft minecraft, ServerAddress address, ServerData data, boolean quickPlay,
            net.minecraft.client.multiplayer.TransferState transfer, CallbackInfo ci) {
        if (!HengstModernMod.ENABLED) {
            return;
        }
        ModernPlatform.recordConnect(data, address);
    }
}
