package io.github.clemensjl.hengst.mod.common.platform;

/**
 * A texture the mod fills with its own pixels (minimap, screenshot thumbnails). Created by
 * {@link Platform#createImage}, drawn with {@link Canvas#image}. Client (render) thread only.
 */
public interface DynamicImage {
    int width();

    int height();

    /** Copies {@code width * height} ARGB pixels, row by row from the top left, into the texture. */
    void upload(int[] argb);

    /** Releases the texture; later uploads are not allowed. Safe to call twice. */
    void close();
}
