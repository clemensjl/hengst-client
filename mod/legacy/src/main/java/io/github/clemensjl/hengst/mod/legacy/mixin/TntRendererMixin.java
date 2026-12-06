package io.github.clemensjl.hengst.mod.legacy.mixin;

import com.mojang.blaze3d.platform.GlStateManager;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyWorld;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.render.entity.EntityRenderDispatcher;
import net.minecraft.client.render.entity.EntityRenderer;
import net.minecraft.client.render.entity.TntEntityRenderer;
import net.minecraft.entity.TntEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 37 TNT countdown, 1.8.9: at the end of {@code TntEntityRenderer.render(TntEntity, DDDFF)} (verified with javap) the
 * countdown is drawn above the block, facing the camera, within the game's 64 blocks for names. Unlike the game's
 * own name label it keeps the depth test throughout (as a sneaking player's name), so it never shows TNT through a
 * wall (spec 1.4). The fuse is {@code TntEntity.fuseTimer}, synced by the server. A custom name stays.
 */
@Mixin(TntEntityRenderer.class)
abstract class TntRendererMixin extends EntityRenderer<TntEntity> {
    private TntRendererMixin(EntityRenderDispatcher dispatcher) {
        super(dispatcher);
    }

    @Inject(method = "render(Lnet/minecraft/entity/TntEntity;DDDFF)V", at = @At("TAIL"), require = 1)
    private void hengst$countdown(TntEntity tnt, double x, double y, double z, float yaw, float tickDelta,
            CallbackInfo ci) {
        if (!HengstLegacyMod.ENABLED || tnt.hasCustomName()
                || tnt.squaredDistanceTo(dispatcher.field_11098) > 64.0 * 64.0) {
            return;
        }
        String label = LegacyWorld.tntLabel(HengstLegacyMod.core(), tnt.fuseTimer);
        if (label == null) {
            return;
        }
        TextRenderer text = getFontRenderer();
        float scale = 0.016666668F * 1.6F;
        GlStateManager.pushMatrix();
        GlStateManager.translate((float) x, (float) y + tnt.height + 0.5F, (float) z);
        GlStateManager.rotate(-dispatcher.yaw, 0.0F, 1.0F, 0.0F);
        GlStateManager.rotate(dispatcher.pitch, 1.0F, 0.0F, 0.0F);
        GlStateManager.scale(-scale, -scale, scale);
        GlStateManager.disableLighting();
        GlStateManager.depthMask(false);
        GlStateManager.enableBlend();
        GlStateManager.blendFuncSeparate(770, 771, 1, 0);
        text.draw(label, -text.getStringWidth(label) / 2, 0, -1);
        GlStateManager.depthMask(true);
        GlStateManager.disableBlend();
        GlStateManager.enableLighting();
        GlStateManager.color(1.0F, 1.0F, 1.0F, 1.0F);
        GlStateManager.popMatrix();
    }
}
