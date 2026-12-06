package io.github.clemensjl.hengst.mod.legacy.mixin;

import com.llamalad7.mixinextras.injector.v2.WrapWithCondition;
import com.llamalad7.mixinextras.sugar.Local;
import com.mojang.blaze3d.platform.GlStateManager;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyWorld;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.render.BufferBuilder;
import net.minecraft.client.render.GameRenderer;
import net.minecraft.client.render.Tessellator;
import net.minecraft.client.render.VertexFormats;
import net.minecraft.entity.Entity;
import net.minecraft.util.profiler.Profiler;
import org.lwjgl.opengl.GL11;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;

/**
 * 49 chunk borders, 1.8.9. The version has no chunk border renderer (no F3+G; that came with 1.9), so the lines are
 * drawn here, at the end of the world in {@code GameRenderer.renderWorld(IFJ)} before the hand (the profiler's switch
 * to "hand", verified with javap), with the world's camera transform and depth test: red lines at the corners of the
 * neighbouring chunks, yellow lines every two blocks on the walls of the camera's chunk and blue lines at the section
 * heights. Nothing is drawn while the server asks for reduced debug info. Nothing allocates.
 */
@Mixin(GameRenderer.class)
abstract class ChunkBordersMixin {
    @Shadow
    private MinecraftClient client;

    @WrapWithCondition(method = "renderWorld(IFJ)V", at = @At(value = "INVOKE_STRING",
            target = "Lnet/minecraft/util/profiler/Profiler;swap(Ljava/lang/String;)V", args = "ldc=hand"),
            require = 1)
    private boolean hengst$chunkBorders(Profiler profiler, String section,
            @Local(argsOnly = true) float tickDelta) {
        if (HengstLegacyMod.ENABLED
                && LegacyWorld.bordersShown(HengstLegacyMod.core(), LegacyWorld.reducedDebugInfo(client))) {
            Entity camera = client.getCameraEntity();
            if (camera != null) {
                draw(camera.prevTickX + (camera.x - camera.prevTickX) * tickDelta,
                        camera.prevTickY + (camera.y - camera.prevTickY) * tickDelta,
                        camera.prevTickZ + (camera.z - camera.prevTickZ) * tickDelta);
            }
        }
        return true;
    }

    private static void draw(double cx, double cy, double cz) {
        int x0 = ((int) Math.floor(cx) >> 4) << 4;
        int z0 = ((int) Math.floor(cz) >> 4) << 4;
        GlStateManager.disableTexture();
        GL11.glLineWidth(1.0F);
        Tessellator tessellator = Tessellator.getInstance();
        BufferBuilder b = tessellator.getBuffer();
        b.begin(GL11.GL_LINES, VertexFormats.POSITION_COLOR);
        // Red: the corners of the chunks around the camera's chunk.
        for (int i = -16; i <= 32; i += 16) {
            for (int k = -16; k <= 32; k += 16) {
                line(b, x0 + i - cx, 0 - cy, z0 + k - cz, x0 + i - cx, 256 - cy, z0 + k - cz, 1f, 0f, 0f);
            }
        }
        // Yellow: every two blocks up the walls of the camera's chunk, blue at the 16 block sections.
        for (int i = 2; i < 16; i += 2) {
            line(b, x0 + i - cx, 0 - cy, z0 - cz, x0 + i - cx, 256 - cy, z0 - cz, 1f, 1f, 0f);
            line(b, x0 + i - cx, 0 - cy, z0 + 16 - cz, x0 + i - cx, 256 - cy, z0 + 16 - cz, 1f, 1f, 0f);
            line(b, x0 - cx, 0 - cy, z0 + i - cz, x0 - cx, 256 - cy, z0 + i - cz, 1f, 1f, 0f);
            line(b, x0 + 16 - cx, 0 - cy, z0 + i - cz, x0 + 16 - cx, 256 - cy, z0 + i - cz, 1f, 1f, 0f);
        }
        for (int y = 0; y <= 256; y += 2) {
            float g = y % 16 == 0 ? 0.25f : 1f;
            float bl = y % 16 == 0 ? 1f : 0f;
            float r = y % 16 == 0 ? 0.25f : 1f;
            double yy = y - cy;
            line(b, x0 - cx, yy, z0 - cz, x0 + 16 - cx, yy, z0 - cz, r, g, bl);
            line(b, x0 + 16 - cx, yy, z0 - cz, x0 + 16 - cx, yy, z0 + 16 - cz, r, g, bl);
            line(b, x0 + 16 - cx, yy, z0 + 16 - cz, x0 - cx, yy, z0 + 16 - cz, r, g, bl);
            line(b, x0 - cx, yy, z0 + 16 - cz, x0 - cx, yy, z0 - cz, r, g, bl);
        }
        tessellator.draw();
        GlStateManager.enableTexture();
    }

    private static void line(BufferBuilder b, double x1, double y1, double z1, double x2, double y2, double z2,
            float r, float g, float bl) {
        b.vertex(x1, y1, z1).color(r, g, bl, 1f).next();
        b.vertex(x2, y2, z2).color(r, g, bl, 1f).next();
    }
}
