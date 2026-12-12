package io.github.clemensjl.hengst.mod.common.platform;

/**
 * The surface of the world as the client has it loaded (minimap, feature 45): the highest block of a column in a chunk
 * the client holds, and its map colour; in a dimension with a ceiling (the Nether) the block at the player's level
 * instead of the roof. No entities, nothing the client has not received. Client thread, must not allocate.
 */
public interface MapView {
    /** A column whose chunk the client has not loaded. */
    long UNLOADED = Long.MIN_VALUE;

    /** No world: every column is unloaded. */
    MapView NONE = (x, z) -> UNLOADED;

    /** The highest block of column (x, z) packed with {@link #pack}, or {@link #UNLOADED}. */
    long surface(int x, int z);

    /** Height and RGB colour in one value. */
    static long pack(int y, int rgb) {
        return ((long) y << 32) | (rgb & 0xFFFFFFL);
    }

    static int y(long surface) {
        return (int) (surface >> 32);
    }

    static int rgb(long surface) {
        return (int) (surface & 0xFFFFFF);
    }
}
