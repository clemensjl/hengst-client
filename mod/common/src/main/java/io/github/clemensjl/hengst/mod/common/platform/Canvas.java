package io.github.clemensjl.hengst.mod.common.platform;

/** Drawing surface for one frame. Coordinates are in scaled GUI pixels. */
public interface Canvas {
    int width();

    int height();

    int fontHeight();

    int textWidth(String text);

    void fill(int x1, int y1, int x2, int y2, int argb);

    void text(String text, int x, int y, int argb, boolean shadow);

    void pushTransform(float translateX, float translateY, float scale);

    void popTransform();

    /** Width and height of an item drawn by {@link #item}, in GUI pixels at scale 1. */
    int ITEM_SIZE = 16;

    /** Width and height of an effect icon drawn by {@link #effectIcon}, in GUI pixels at scale 1. */
    int EFFECT_ICON_SIZE = 18;

    /**
     * Draws a stack from {@link ItemView} as the game draws it in an inventory slot (without count and durability
     * bar), {@link #ITEM_SIZE} square with its top left corner at (x, y). Must not allocate. The default draws nothing.
     */
    default void item(Object stack, int x, int y) {}

    /**
     * Draws the icon of an effect from {@link ItemView}, {@link #EFFECT_ICON_SIZE} square with its top left corner at
     * (x, y). Must not allocate. The default draws nothing.
     */
    default void effectIcon(Object effect, int x, int y) {}

    /** M8: the whole image scaled into the rectangle (x, y, w, h). Must not allocate. The default draws nothing. */
    default void image(DynamicImage image, int x, int y, int w, int h) {}
}
