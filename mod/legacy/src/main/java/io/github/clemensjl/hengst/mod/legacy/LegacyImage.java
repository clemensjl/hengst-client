package io.github.clemensjl.hengst.mod.legacy;

import io.github.clemensjl.hengst.mod.common.platform.DynamicImage;
import net.minecraft.client.texture.NativeImageBackedTexture;

/**
 * M8 on 1.8.9: a texture of the mod's own pixels. A {@code NativeImageBackedTexture} the mod owns itself, never
 * registered with the texture manager ({@code TextureManager.close} would delete the GL texture but keep the map
 * entry); {@link #close} deletes the GL texture with {@code clearGlId}. Render thread only.
 */
final class LegacyImage implements DynamicImage {
    private final int width;
    private final int height;
    private NativeImageBackedTexture texture;

    LegacyImage(int width, int height) {
        this.width = width;
        this.height = height;
        this.texture = new NativeImageBackedTexture(width, height);
    }

    /** The GL texture id, or -1 once closed (never creates a new one after close). */
    int glId() {
        NativeImageBackedTexture t = texture;
        return t == null ? -1 : t.getGlId();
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
        NativeImageBackedTexture t = texture;
        if (t == null || argb.length < width * height) {
            return;
        }
        System.arraycopy(argb, 0, t.getPixels(), 0, width * height);
        t.upload();
    }

    @Override
    public void close() {
        NativeImageBackedTexture t = texture;
        if (t != null) {
            texture = null;
            t.clearGlId();
        }
    }
}
