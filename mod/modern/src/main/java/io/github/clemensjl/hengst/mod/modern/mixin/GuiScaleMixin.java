package io.github.clemensjl.hengst.mod.modern.mixin;

import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernRender;
import net.minecraft.client.Minecraft;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;

/**
 * 48 GUI scale: the GUI scale is computed in one place, {@code Window.calculateScale(guiScale option, unicode)} inside
 * {@code Minecraft.resizeGui()} (26.3) or {@code Minecraft.resizeDisplay()} (1.21.11). The option passed in becomes the
 * mod's; the option itself keeps the player's value. The other caller of {@code calculateScale} (the slider's maximum
 * in {@code Options}) passes 0 and stays the game's. ModernRender resizes once when the mod's value changes.
 */
@Mixin(Minecraft.class)
abstract class GuiScaleMixin {
    //? if >=26.1 {
    private static final String METHOD = "resizeGui";
    //?} else {
    /*private static final String METHOD = "resizeDisplay";
    *///?}

    @ModifyArg(method = METHOD, at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/platform/Window;calculateScale(IZ)I"), index = 0, require = 1)
    private int hengst$guiScale(int vanilla) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        return ModernRender.guiScale(HengstModernMod.core(), vanilla);
    }
}
