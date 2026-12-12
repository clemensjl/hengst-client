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
import org.spongepowered.asm.mixin.Unique;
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
 *       removes the stored line before it and its wrapped lines from the front of the shown ones (remembered when
 *       they were added: the wrapped list in addMessage), without a reset;
 *   <li>search: a line without the query is not shown; a new one is still stored as the game stores it, so it shows
 *       once the query changes (one reset in the next client tick);
 *   <li>every handler that calls into the mod goes through a fenced LegacyChat entry: a failure acts as the game;
 *   <li>clear() (whenever the game empties the chat) resets the stack.
 * </ul>
 * While both tweaks are off every handler returns after a field and a volatile read and changes nothing.
 */
@Mixin(ChatHud.class)
abstract class ChatHudMixin implements LegacyChat.ChatAccess {
    @Shadow @Final private List<ChatHudLine> messages;
    @Shadow @Final private List<ChatHudLine> visibleMessages;

    // The stored text whose wrapped lines are the newest shown ones, how many there are and the newest of them (the
    // first shown line's text, compared by identity before anything is removed). Null when unknown.
    @Unique private Text hengst$pending;
    @Unique private Text hengst$front;
    @Unique private Text hengst$frontTop;
    @Unique private int hengst$frontLines;

    @Shadow
    public abstract void removeMessage(int id);

    @Shadow
    public abstract void reset();

    @Shadow
    public abstract void scroll(int lines);

    @ModifyConstant(method = "addMessage(Lnet/minecraft/text/Text;IIZ)V", constant = @Constant(intValue = 100),
            require = 1, allow = 2)
    private int hengst$history(int game) {
        return HengstLegacyMod.ENABLED ? LegacyChat.onHistory(game) : game;
    }

    /** The wrapped lines of a line that is shown (only reached if the search did not cancel): remembered as front. */
    @ModifyVariable(method = "addMessage(Lnet/minecraft/text/Text;IIZ)V", at = @At("STORE"), ordinal = 0,
            require = 1)
    private List<Text> hengst$wrapped(List<Text> lines) {
        if (HengstLegacyMod.ENABLED) {
            hengst$front = hengst$pending;
            hengst$frontLines = lines.size();
            hengst$frontTop = lines.isEmpty() ? null : lines.get(lines.size() - 1);
        }
        return lines;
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
        hengst$pending = message;
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(ChatTweak.NUMBER) || LegacyChat.onShown(message)) {
            return;
        }
        if (!refresh) { // a new line while searching: stored as the game stores it, not shown
            if (id != 0) {
                removeMessage(id);
            }
            messages.add(0, new ChatHudLine(tick, message, id));
            int max = LegacyChat.onHistory(100);
            while (messages.size() > max) {
                messages.remove(messages.size() - 1);
            }
        }
        ci.cancel();
    }

    @Inject(method = "clear", at = @At("HEAD"), require = 1)
    private void hengst$cleared(CallbackInfo ci) {
        hengst$front = null;
        hengst$frontTop = null;
        if (HengstLegacyMod.ENABLED) {
            LegacyChat.onCleared();
        }
    }

    @Override
    public void hengst$refresh() {
        reset();
    }

    /**
     * The stored line goes; its wrapped lines go from the shown ones only if they are still the newest shown (the
     * remembered front, checked by the identity of the first shown line's text), else the shown lines stay as they
     * are (the line was hidden by the search, or removeMessage changed the shown lines since). Nothing is rebuilt.
     */
    @Override
    public boolean hengst$dropNewest(Text line) {
        if (messages.isEmpty() || messages.get(0).getText() != line) {
            return false;
        }
        messages.remove(0);
        int n = hengst$frontLines;
        if (line == hengst$front && n > 0 && visibleMessages.size() >= n
                && visibleMessages.get(0).getText() == hengst$frontTop) {
            for (int i = 0; i < n; i++) {
                visibleMessages.remove(0);
            }
            scroll(-n);
        }
        hengst$front = null;
        hengst$frontTop = null;
        return true;
    }
}
