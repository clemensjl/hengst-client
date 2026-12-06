package io.github.clemensjl.hengst.mod.modern;

import com.mojang.blaze3d.platform.NativeImage;
import io.github.clemensjl.hengst.mod.common.platform.DynamicImage;
import net.minecraft.client.Minecraft;
import net.minecraft.client.renderer.texture.DynamicTexture;
import net.minecraft.resources.Identifier;

/**
 * M8: a texture of the mod's own pixels ({@code DynamicTexture} over a {@code NativeImage}), registered under
 * {@code hengst:dynamic/<n>} and released through the texture manager ({@code TextureManager.release} removes and
 * closes it). Render thread only.
 */
final class ModernImage implements DynamicImage {
    private static int next;

    private final int width;
    private final int height;
    private final Identifier id;
    private DynamicTexture texture;

    ModernImage(int width, int height) {
        this.width = width;
        this.height = height;
        this.id = Identifier.fromNamespaceAndPath("hengst", "dynamic/" + next++);
        String label = "hengst " + id;
        this.texture = new DynamicTexture(() -> label, new NativeImage(width, height, true));
        Minecraft.getInstance().getTextureManager().register(id, texture);
    }

    Identifier id() {
        return id;
    }

    boolean open() {
        return texture != null;
    }

    @Override
    public int width() {
        return width;
    }

    @Override
    public int height() {
        return height;
    }

    @Override
    public void upload(int[] argb) {
        DynamicTexture t = texture;
        if (t == null || argb.length < width * height) {
            return;
        }
        NativeImage image = t.getPixels();
        int i = 0;
        for (int y = 0; y < height; y++) {
            for (int x = 0; x < width; x++) {
                image.setPixel(x, y, argb[i++]);
            }
        }
        t.upload();
    }

    @Override
    public void close() {
        if (texture != null) {
            texture = null;
            Minecraft.getInstance().getTextureManager().release(id);
        }
    }
}
