package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.common.chat.ChatTweak;
import io.github.clemensjl.hengst.mod.common.chat.NickHiderTweak;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyChat;
import java.util.List;
import net.minecraft.client.gui.hud.ChatHud;
import net.minecraft.client.gui.hud.ChatHudLine;
import net.minecraft.text.Text;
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
 * 42 chat and 47 nick hider in the 1.8.9 chat. Read in the mapped 1.8.9 classes (javap): every new line goes through
 * {@code addMessage(Text, int)} ({@code addMessage(Text)} passes id 0), which calls the private
 * {@code addMessage(Text, int id, int tick, boolean refresh)}: that removes older lines with the same id (id not 0),
 * wraps the line into {@code visibleMessages} and, unless {@code refresh}, stores it first in {@code messages}; each list
 * is trimmed at a constant 100 (the only two in the method). {@code reset()} clears the shown lines and re-adds every
 * stored one with {@code refresh} true.
 *
 * <ul>
 *   <li>history: both 100s become the tweak's length while 42 is on;
 *   <li>a new line: the own name replaced, time stamp and stack count added (LegacyChat.decorate); a stacked repeat
 *       removes the stored line before it and calls reset;
 *   <li>search: a line without the query is not shown; a new one is still stored as the game stores it, so it shows
 *       once the query changes (reset);
 *   <li>clear() (whenever the game empties the chat) resets the stack.
 * </ul>
 * While both tweaks are off every handler returns after a field and a volatile read and changes nothing.
 */
@Mixin(ChatHud.class)
abstract class ChatHudMixin implements LegacyChat.ChatAccess {
    @Shadow @Final private List<ChatHudLine> messages;

    @Shadow
    public abstract void removeMessage(int id);

    @ModifyConstant(method = "addMessage(Lnet/minecraft/text/Text;IIZ)V", constant = @Constant(intValue = 100),
            require = 1, allow = 2)
    private int hengst$history(int game) {
        return LegacyChat.history(HengstLegacyMod.core(), game);
    }

    @ModifyVariable(method = "addMessage(Lnet/minecraft/text/Text;I)V", at = @At("HEAD"), argsOnly = true,
            ordinal = 0, require = 1)
    private Text hengst$decorate(Text message) {
        if (!HengstLegacyMod.ENABLED
                || (!FeatureState.on(ChatTweak.NUMBER) && !FeatureState.on(NickHiderTweak.NUMBER))) {
            return message;
        }
        return LegacyChat.onAddMessage(this, message);
    }

    @Inject(method = "addMessage(Lnet/minecraft/text/Text;IIZ)V", at = @At("HEAD"), cancellable = true, require = 1)
    private void hengst$search(Text message, int id, int tick, boolean refresh, CallbackInfo ci) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(ChatTweak.NUMBER)
                || LegacyChat.shown(HengstLegacyMod.core(), message)) {
            return;
        }
        if (!refresh) { // a new line while searching: stored as the game stores it, not shown
            if (id != 0) {
                removeMessage(id);
            }
            messages.add(0, new ChatHudLine(tick, message, id));
            int max = LegacyChat.history(HengstLegacyMod.core(), 100);
            while (messages.size() > max) {
                messages.remove(messages.size() - 1);
            }
        }
        ci.cancel();
    }

    @Inject(method = "clear", at = @At("HEAD"), require = 1)
    private void hengst$cleared(CallbackInfo ci) {
        if (HengstLegacyMod.ENABLED) {
            LegacyChat.onClear(HengstLegacyMod.core());
        }
    }

    @Override
    public boolean hengst$dropNewest(Text line) {
        if (messages.isEmpty() || messages.get(0).getText() != line) {
            return false;
        }
        messages.remove(0);
        return true;
    }
}
