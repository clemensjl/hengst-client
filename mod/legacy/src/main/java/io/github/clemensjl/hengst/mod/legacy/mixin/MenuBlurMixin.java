package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyRender;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.screen.Screen;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 48 menu blur, 1.8.9: {@code Screen.renderBackground(I)V} is where screens draw their background; with a world open
 * it is the dark gradient over the frame. Before it the frame gets the game's blur shader (LegacyRender).
 */
@Mixin(Screen.class)
abstract class MenuBlurMixin {
    @Shadow protected MinecraftClient client;

    @Inject(method = "renderBackground(I)V", at = @At("HEAD"), require = 1)
    private void hengst$menuBlur(int alpha, CallbackInfo ci) {
        if (!HengstLegacyMod.ENABLED || client == null || client.world == null) {
            return;
        }
        LegacyRender.blurBehindScreen(client, HengstLegacyMod.core());
    }
}
