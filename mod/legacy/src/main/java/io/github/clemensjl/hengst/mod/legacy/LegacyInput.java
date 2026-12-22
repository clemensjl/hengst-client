package io.github.clemensjl.hengst.mod.legacy;

import io.github.clemensjl.hengst.mod.common.platform.UiKey;
import org.lwjgl.input.Keyboard;

/**
 * Pure translations from LWJGL 2 input values to the core's conventions. The Keyboard values are compile-time
 * constants, so nothing here loads LWJGL.
 */
final class LegacyInput {
    /** Returned by {@link #button} and {@link #buttonOfKeyCode} for anything but left, right and middle. */
    static final int OTHER_BUTTON = -1;

    /**
     * Key-binding code of LWJGL mouse button 0: MinecraftClient.tick passes {@code Mouse.getEventButton() - 100} to
     * KeyBinding.setKeyPressed, and GameOptions binds attack to -100, use to -99, pick block to -98.
     */
    static final int MOUSE_KEY_CODE_OFFSET = -100;

    private LegacyInput() {
    }

    /**
     * {@code Mouse.getEventButton()} (0 left, 1 right, 2 middle, -1 for move and wheel events) to the core's 0 left,
     * 1 right, 2 middle; {@link #OTHER_BUTTON} for the rest.
     */
    static int button(int lwjglButton) {
        return lwjglButton >= 0 && lwjglButton <= 2 ? lwjglButton : OTHER_BUTTON;
    }

    /** A key-binding code to the mouse button it stands for; keyboard codes are {@link #OTHER_BUTTON}. */
    static int buttonOfKeyCode(int code) {
        return code < 0 ? button(code - MOUSE_KEY_CODE_OFFSET) : OTHER_BUTTON;
    }

    /** An LWJGL 2 key code ({@code Keyboard.getEventKey()}) to the keys the mod's screens understand. */
    static UiKey uiKey(int key) {
        switch (key) {
            case Keyboard.KEY_ESCAPE:
                return UiKey.ESCAPE;
            case Keyboard.KEY_RETURN:
            case Keyboard.KEY_NUMPADENTER:
                return UiKey.ENTER;
            case Keyboard.KEY_BACK:
                return UiKey.BACKSPACE;
            case Keyboard.KEY_DELETE:
                return UiKey.DELETE;
            case Keyboard.KEY_TAB:
                return UiKey.TAB;
            case Keyboard.KEY_LEFT:
                return UiKey.LEFT;
            case Keyboard.KEY_RIGHT:
                return UiKey.RIGHT;
            case Keyboard.KEY_UP:
                return UiKey.UP;
            case Keyboard.KEY_DOWN:
                return UiKey.DOWN;
            case Keyboard.KEY_HOME:
                return UiKey.HOME;
            case Keyboard.KEY_END:
                return UiKey.END;
            default:
                return UiKey.OTHER;
        }
    }

    /** A typed character for the core's text fields: 0 for none, control characters (C0, DEL, C1) and surrogates. */
    static char typedChar(char c) {
        if (c < 0x20 || (c >= 0x7F && c <= 0x9F) || Character.isSurrogate(c)) {
            return 0;
        }
        return c;
    }

    /** Raw window x (pixels from the left) to a scaled GUI x, as Screen.handleMouse computes it. */
    static int guiX(int rawX, int guiWidth, int displayWidth) {
        return rawX * guiWidth / displayWidth;
    }

    /** Raw window y (LWJGL counts from the bottom) to a scaled GUI y from the top, as Screen.handleMouse computes it. */
    static int guiY(int rawY, int guiHeight, int displayHeight) {
        return guiHeight - rawY * guiHeight / displayHeight - 1;
    }

    /**
     * The GUI scale factor exactly as the constructor of {@code net.minecraft.client.util.Window} computes it, without
     * allocating a Window: the largest factor up to the option (0 = auto) that keeps at least 320 x 240 GUI pixels,
     * made even (unless 1) when the unicode font is forced.
     */
    static int guiScale(int width, int height, int guiScaleOption, boolean unicodeFont) {
        int max = guiScaleOption == 0 ? 1000 : guiScaleOption;
        int scale = 1;
        while (scale < max && width / (scale + 1) >= 320 && height / (scale + 1) >= 240) {
            scale++;
        }
        if (unicodeFont && scale % 2 != 0 && scale != 1) {
            scale--;
        }
        return scale;
    }

    /** Window.getWidth()/getHeight(): the window size divided by the scale, rounded up. */
    static int guiSize(int size, int scale) {
        return (size + scale - 1) / scale;
    }
}
