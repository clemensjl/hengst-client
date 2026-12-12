package io.github.clemensjl.hengst.mod.modern.mixin;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
//? if >=26.1 {
import com.mojang.renderpearl.api.pipeline.RenderPipeline;
//?} else {
/*import com.mojang.blaze3d.pipeline.RenderPipeline;
*///?}
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.CrosshairTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.OverlaysTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ScoreboardTweak;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernTweaks;
import net.minecraft.client.gui.Font;
//? if >=26.1 {
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.Hud;
//?} else {
/*import net.minecraft.client.gui.Gui;
import net.minecraft.client.gui.GuiGraphics;
*///?}
import net.minecraft.network.chat.Component;
import net.minecraft.resources.Identifier;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;

/**
 * The parts of 17, 26 and 38 that sit inside the game's HUD methods (26.3 {@code Hud}, 1.21.11 {@code Gui}; both read in
 * the mapped sources of the build). The scoreboard's position and scale and the boss bar are Fabric HUD element
 * wrappers instead (ModernTweaks). Every handler reads {@link HengstModernMod#ENABLED} and {@link FeatureState#on}
 * first and returns the game's own value while either is false.
 *
 * <ul>
 * <li>Crosshair (26): {@code extractCrosshair}/{@code renderCrosshair} draw the crosshair sprite with
 * {@code blitSprite(pipeline, CROSSHAIR_SPRITE, (w - 15) / 2, (h - 15) / 2, 15, 15)} only in first person, not as a
 * spectator without a target and not with the 3D debug crosshair; the attack indicator follows with the same
 * {@code blitSprite} overload. The condition skips only the call whose sprite is the crosshair, so the game's own
 * visibility rules and the attack indicator stay. Not a {@code replaceElement(CROSSHAIR)}: that would replace the
 * attack indicator too, or copy the visibility rules (one of them is a private spectator check).</li>
 * <li>Pumpkin (38): {@code extractCameraOverlays}/{@code renderCameraOverlays} draw every equipped item's camera
 * overlay (the carved pumpkin sets {@code misc/pumpkinblur}) and the powder snow outline through
 * {@code extractTextureOverlay}/{@code renderTextureOverlay}; only the pumpkin's texture is skipped.</li>
 * <li>Scoreboard background and numbers (17): {@code displayScoreboardSidebar} fills the title row
 * ({@code getBackgroundColor(0.4F)}) and the lines ({@code getBackgroundColor(0.3F)}) with {@code fill(IIIII)}, then
 * draws the title (text call 0), each name (1) and each score (2) with the {@code (Font, Component, int, int, int,
 * boolean)} text call.</li>
 * </ul>
 */
//? if >=26.1 {
@Mixin(Hud.class)
//?} else {
/*@Mixin(Gui.class)
*///?}
abstract class GuiTweaksMixin {
    //? if >=26.1 {
    @WrapWithCondition(method = "extractCrosshair", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/gui/GuiGraphicsExtractor;blitSprite(Lcom/mojang/renderpearl/api/pipeline/RenderPipeline;Lnet/minecraft/resources/Identifier;IIII)V"),
            require = 1)
    private boolean hengst$crosshair(GuiGraphicsExtractor graphics, RenderPipeline pipeline, Identifier sprite, int x,
            int y, int width, int height) {
    //?} else {
    /*@WrapWithCondition(method = "renderCrosshair", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/gui/GuiGraphics;blitSprite(Lcom/mojang/blaze3d/pipeline/RenderPipeline;Lnet/minecraft/resources/Identifier;IIII)V"),
            require = 1)
    private boolean hengst$crosshair(GuiGraphics graphics, RenderPipeline pipeline, Identifier sprite, int x,
            int y, int width, int height) {
    *///?}
        if (!HengstModernMod.ENABLED || !FeatureState.on(CrosshairTweak.NUMBER)) {
            return true;
        }
        return ModernTweaks.drawVanillaCrosshair(HengstModernMod.core(), graphics, sprite);
    }

    //? if >=26.1 {
    @WrapWithCondition(method = "extractCameraOverlays", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/gui/Hud;extractTextureOverlay(Lnet/minecraft/client/gui/GuiGraphicsExtractor;Lnet/minecraft/resources/Identifier;F)V"),
            require = 1)
    private boolean hengst$cameraOverlay(Hud hud, GuiGraphicsExtractor graphics, Identifier texture, float alpha) {
    //?} else {
    /*@WrapWithCondition(method = "renderCameraOverlays", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/gui/Gui;renderTextureOverlay(Lnet/minecraft/client/gui/GuiGraphics;Lnet/minecraft/resources/Identifier;F)V"),
            require = 1)
    private boolean hengst$cameraOverlay(Gui gui, GuiGraphics graphics, Identifier texture, float alpha) {
    *///?}
        if (!HengstModernMod.ENABLED || !FeatureState.on(OverlaysTweak.NUMBER)) {
            return true;
        }
        return ModernTweaks.drawCameraOverlay(HengstModernMod.core(), texture);
    }

    //? if >=26.1 {
    @ModifyArg(method = "displayScoreboardSidebar", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/gui/GuiGraphicsExtractor;fill(IIIII)V"), index = 4, require = 1)
    //?} else {
    /*@ModifyArg(method = "displayScoreboardSidebar", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/gui/GuiGraphics;fill(IIIII)V"), index = 4, require = 1)
    *///?}
    private int hengst$scoreboardBackground(int argb) {
        if (!HengstModernMod.ENABLED || !FeatureState.on(ScoreboardTweak.NUMBER)) {
            return argb;
        }
        return ModernTweaks.scoreboardBackground(HengstModernMod.core(), argb);
    }

    //? if >=26.1 {
    @WrapWithCondition(method = "displayScoreboardSidebar", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/gui/GuiGraphicsExtractor;text(Lnet/minecraft/client/gui/Font;Lnet/minecraft/network/chat/Component;IIIZ)V",
            ordinal = 2), require = 1)
    private boolean hengst$scoreText(GuiGraphicsExtractor graphics, Font font, Component text, int x, int y, int color,
            boolean shadow) {
    //?} else {
    /*@WrapWithCondition(method = "displayScoreboardSidebar", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/gui/GuiGraphics;drawString(Lnet/minecraft/client/gui/Font;Lnet/minecraft/network/chat/Component;IIIZ)V",
            ordinal = 2), require = 1)
    private boolean hengst$scoreText(GuiGraphics graphics, Font font, Component text, int x, int y, int color,
            boolean shadow) {
    *///?}
        if (!HengstModernMod.ENABLED || !FeatureState.on(ScoreboardTweak.NUMBER)) {
            return true;
        }
        return ModernTweaks.drawScoreText(HengstModernMod.core());
    }
}
