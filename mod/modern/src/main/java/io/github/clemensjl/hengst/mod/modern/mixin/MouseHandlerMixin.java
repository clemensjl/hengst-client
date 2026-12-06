package io.github.clemensjl.hengst.mod.modern.mixin;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernCamera;
import net.minecraft.client.MouseHandler;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.client.input.MouseButtonInfo;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * Every physical mouse button press and release, before the game routes it to a screen or a key binding. No Fabric
 * API event fits: ScreenMouseEvents only fire while a screen is open, and there is no raw button event in game.
 */
@Mixin(MouseHandler.class)
abstract class MouseHandlerMixin {
    @Inject(method = "onButton", at = @At("HEAD"), require = 1)
    private void hengst$onButton(long handle, MouseButtonInfo rawButtonInfo, int action, CallbackInfo ci) {
        if (!HengstModernMod.ENABLED) {
            return;
        }
        // action: 1 press, 0 release (26.3 SDLEventHandler.handleMouseButtonEvent, 1.21.11 GLFW_PRESS/GLFW_RELEASE
        // through MouseHandler.setup). The button code is mapped through the node's InputConstants.
        HengstModernMod.onMouseButton(rawButtonInfo.button(), action == 1);
    }

    /**
     * 23 and 24: the player's turn from the mouse ({@code turnPlayer}, the only caller of {@code LocalPlayer.turn} in
     * this class). While the mod runs, {@link ModernCamera#turn} turns the player itself (slower while zooming) or the
     * freelook camera instead, and the game's call is skipped.
     */
    @WrapWithCondition(method = "turnPlayer", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/player/LocalPlayer;turn(DD)V"), require = 1)
    private boolean hengst$turn(LocalPlayer player, double dx, double dy) {
        if (!HengstModernMod.ENABLED) {
            return true;
        }
        ModernCamera.turn(HengstModernMod.core(), dx, dy, ModernCamera.PLAYER);
        return false;
    }
}
