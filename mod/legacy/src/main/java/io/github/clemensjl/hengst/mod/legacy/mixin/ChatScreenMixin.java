package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyChat;
import net.minecraft.client.gui.screen.ChatScreen;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.widget.TextFieldWidget;
import org.lwjgl.input.Keyboard;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 42: the search bar above the chat lines of the open 1.8.9 chat. The game's {@code ChatScreen} (javap: {@code init},
 * {@code render(IIF)}, {@code keyPressed(CI)}, {@code mouseClicked(III)}, {@code removed}) gets a second text field:
 * a click on it takes the focus from the chat input, typing there filters the shown lines (literal, at most 64
 * characters; the game's field already drops formatting and control characters), Enter there sends nothing, Escape
 * closes the chat as before, and closing clears the query. A re-initialised screen (window resized) gets a field that
 * shows the query still in force. Without the tweak or its search option no field exists and every handler returns at
 * the null check; creating and drawing the field are fenced (a failure leaves the chat as the game has it).
 */
@Mixin(ChatScreen.class)
abstract class ChatScreenMixin extends Screen {
    @Shadow protected TextFieldWidget chatField;

    @Unique private TextFieldWidget hengst$search;

    @Inject(method = "init", at = @At("TAIL"), require = 1)
    private void hengst$addSearch(CallbackInfo ci) {
        hengst$search = null;
        if (HengstLegacyMod.ENABLED) {
            hengst$search = LegacyChat.onSearchInit(textRenderer, height);
        }
    }

    @Inject(method = "render", at = @At("TAIL"), require = 1)
    private void hengst$drawSearch(int mouseX, int mouseY, float delta, CallbackInfo ci) {
        if (hengst$search != null) {
            LegacyChat.onSearchRender(hengst$search, textRenderer);
        }
    }

    @Inject(method = "keyPressed", at = @At("HEAD"), cancellable = true, require = 1)
    private void hengst$typeSearch(char id, int code, CallbackInfo ci) {
        if (hengst$search == null || !hengst$search.isFocused() || code == Keyboard.KEY_ESCAPE) {
            return;
        }
        hengst$search.keyPressed(id, code);
        LegacyChat.onQuery(HengstLegacyMod.core(), hengst$search.getText());
        ci.cancel();
    }

    @Inject(method = "mouseClicked", at = @At("HEAD"), cancellable = true, require = 1)
    private void hengst$clickSearch(int x, int y, int button, CallbackInfo ci) {
        if (hengst$search == null) {
            return;
        }
        hengst$search.mouseClicked(x, y, button);
        chatField.setFocused(!hengst$search.isFocused());
        if (hengst$search.isFocused()) {
            ci.cancel();
        }
    }

    @Inject(method = "removed", at = @At("HEAD"), require = 1)
    private void hengst$clearSearch(CallbackInfo ci) {
        if (hengst$search != null) {
            hengst$search = null;
            LegacyChat.onQuery(HengstLegacyMod.core(), "");
        }
    }
}
