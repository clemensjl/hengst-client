package io.github.clemensjl.hengst.mod.common.testutil;

import io.github.clemensjl.hengst.mod.common.platform.DynamicImage;

/** A texture that remembers its last upload, how many uploads it had and whether it was closed. */
public final class FakeImage implements DynamicImage {
    public final int width;
    public final int height;
    public int[] pixels;
    public int uploads;
    public boolean closed;

    public FakeImage(int width, int height) {
        this.width = width;
        this.height = height;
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
        if (closed) {
            throw new IllegalStateException("upload after close");
        }
        if (pixels == null || pixels.length != argb.length) {
            pixels = new int[argb.length];
        }
        System.arraycopy(argb, 0, pixels, 0, argb.length); // a copy, reused: the allocation tests upload every tick
        uploads++;
    }

    @Override
    public void close() {
        closed = true;
    }

    @Override
    public String toString() {
        return "image" + width + "x" + height;
    }
}
