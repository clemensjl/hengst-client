package io.github.clemensjl.hengst.mod.modern.mixin;

import io.github.clemensjl.hengst.mod.common.chat.ChatTweak;
import io.github.clemensjl.hengst.mod.common.chat.NickHiderTweak;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernChat;
import java.util.List;
//? if >=26.1 {
import net.minecraft.client.multiplayer.chat.GuiMessage;
//?} else {
/*import net.minecraft.client.GuiMessage;
*///?}
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.network.chat.Component;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Constant;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.ModifyConstant;
import org.spongepowered.asm.mixin.injection.ModifyVariable;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 42 chat and 47 nick hider in the chat. Read in the mapped classes of both nodes (javap): every chat line goes
 * through {@code addMessage} (1.21.11 public with signature and tag, 26.3 private with signature, source and tag),
 * which stores a {@code GuiMessage} first in {@code allMessages} ({@code addMessageToQueue}) and its wrapped lines first
 * in {@code trimmedMessages} ({@code addMessageToDisplayQueue}); each of the two trims its list at the only constant
 * 100 of the method. {@code refreshTrimmedMessages} clears the shown lines and re-adds every stored one through
 * {@code addMessageToDisplayQueue}.
 *
 * <ul>
 *   <li>history: both 100s become the tweak's length (100 to 1000) while 42 is on;
 *   <li>a new line: the own name replaced, time stamp and stack count added (ModernChat.decorate); a stacked repeat
 *       removes the stored line before it and rebuilds the shown lines;
 *   <li>search: a stored line that does not contain the query is not added to the shown lines (cancel at the head of
 *       addMessageToDisplayQueue); the query changes rebuild the shown lines;
 *   <li>clearMessages (world left, F3+D) resets the stack.
 * </ul>
 * While both tweaks are off every handler returns after a field and a volatile read and changes nothing. Only the
 * display changes: the line the server sent (signature, reporting, narration) is not touched.
 */
@Mixin(ChatComponent.class)
abstract class ChatComponentMixin implements ModernChat.ChatAccess {
    @Shadow @Final private List<GuiMessage> allMessages;

    @Shadow
    protected abstract void refreshTrimmedMessages();

    @ModifyConstant(method = "addMessageToQueue", constant = @Constant(intValue = 100), require = 1, allow = 1)
    private int hengst$storedLines(int game) {
        return ModernChat.history(HengstModernMod.core(), game);
    }

    @ModifyConstant(method = "addMessageToDisplayQueue", constant = @Constant(intValue = 100), require = 1, allow = 1)
    private int hengst$shownLines(int game) {
        return ModernChat.history(HengstModernMod.core(), game);
    }

    //? if >=26.1 {
    @ModifyVariable(method = "addMessage(Lnet/minecraft/network/chat/Component;Lnet/minecraft/network/chat/MessageSignature;Lnet/minecraft/client/multiplayer/chat/GuiMessageSource;Lnet/minecraft/client/multiplayer/chat/GuiMessageTag;)V",
            at = @At("HEAD"), argsOnly = true, ordinal = 0, require = 1)
    //?} else {
    /*@ModifyVariable(method = "addMessage(Lnet/minecraft/network/chat/Component;Lnet/minecraft/network/chat/MessageSignature;Lnet/minecraft/client/GuiMessageTag;)V",
            at = @At("HEAD"), argsOnly = true, ordinal = 0, require = 1)
    *///?}
    private Component hengst$decorate(Component message) {
        if (!HengstModernMod.ENABLED
                || (!FeatureState.on(ChatTweak.NUMBER) && !FeatureState.on(NickHiderTweak.NUMBER))) {
            return message;
        }
        return ModernChat.onAddMessage(this, message);
    }

    @Inject(method = "addMessageToDisplayQueue", at = @At("HEAD"), cancellable = true, require = 1)
    private void hengst$search(GuiMessage message, CallbackInfo ci) {
        if (!HengstModernMod.ENABLED || !FeatureState.on(ChatTweak.NUMBER)) {
            return;
        }
        if (!ModernChat.shown(HengstModernMod.core(), message.content())) {
            ci.cancel();
        }
    }

    @Inject(method = "clearMessages", at = @At("HEAD"), require = 1)
    private void hengst$cleared(boolean history, CallbackInfo ci) {
        if (HengstModernMod.ENABLED) {
            ModernChat.onClear(HengstModernMod.core());
        }
    }

    @Override
    public void hengst$refresh() {
        refreshTrimmedMessages();
    }

    @Override
    public boolean hengst$dropNewest(Component line) {
        if (allMessages.isEmpty() || allMessages.get(0).content() != line) {
            return false;
        }
        allMessages.remove(0);
        return true;
    }
}
