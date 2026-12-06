package io.github.clemensjl.hengst.mod.legacy.mixin;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.mojang.blaze3d.platform.GlStateManager;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyWorld;
import net.minecraft.client.render.WorldRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

/**
 * 29 block outline, 1.8.9 ({@code WorldRenderer.drawBlockOutline}, verified with javap): the game sets the line colour
 * with {@code GlStateManager.color(0, 0, 0, 0.4)} (first call) before it draws the box; that call gets the core's
 * colour and opacity. The line width stays the game's.
 */
@Mixin(WorldRenderer.class)
abstract class OutlineMixin {
    @WrapWithCondition(method = "drawBlockOutline", at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/platform/GlStateManager;color(FFFF)V", ordinal = 0), require = 1)
    private boolean hengst$colour(float r, float g, float b, float a) {
        if (!HengstLegacyMod.ENABLED) {
            return true;
        }
        int game = Math.round(a * 255f) << 24 | Math.round(r * 255f) << 16 | Math.round(g * 255f) << 8
                | Math.round(b * 255f);
        int argb = LegacyWorld.outlineColor(HengstLegacyMod.core(), game);
        if (argb == game) {
            return true;
        }
        GlStateManager.color((argb >> 16 & 255) / 255f, (argb >> 8 & 255) / 255f, (argb & 255) / 255f,
                (argb >>> 24) / 255f);
        return false;
    }
}
