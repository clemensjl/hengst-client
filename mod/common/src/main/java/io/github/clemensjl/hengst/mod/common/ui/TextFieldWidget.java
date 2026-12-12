package io.github.clemensjl.hengst.mod.common.ui;

import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.UiKey;
import java.util.function.Consumer;

/**
 * A one-line text field (M6): an optional label on the left, the field on the right (the whole width without a label).
 * Takes typed characters while focused (a click inside gives the focus, a click elsewhere or Enter takes it), refuses
 * formatting codes, control characters and surrogates, and holds at most {@code maxLength} characters. Every change
 * goes to {@code onChange} with the raw text; the receiver cleans what it stores. The shown part (the end of a text
 * that does not fit) and the cursor position are computed when the text, the cursor or the width change, not per frame.
 */
public final class TextFieldWidget extends Widget {
    private static final int FIELD_BG = 0xFF101010;
    private static final int BORDER = 0xFF808080;
    private static final int MUTED = 0xFF808080;

    private final String label;
    private final String placeholder;
    private final int maxLength;
    private final Consumer<String> onChange;
    private final StringBuilder value = new StringBuilder();
    private String text = "";
    private int cursor;
    private boolean focused;
    // Cache for render: the shown tail, its start index and the cursor's x offset, for this text, cursor and width.
    private String cachedFor;
    private int cachedCursor = -1;
    private int cachedWidth = -1;
    private String shown = "";
    private int cursorX;

    public TextFieldWidget(String label, String placeholder, int maxLength, String initial, Consumer<String> onChange) {
        this.label = label == null ? "" : label;
        this.placeholder = placeholder == null ? "" : placeholder;
        this.maxLength = Math.max(1, maxLength);
        this.onChange = onChange;
        if (initial != null) {
            for (int i = 0; i < initial.length() && value.length() < this.maxLength; i++) {
                if (allowed(initial.charAt(i))) {
                    value.append(initial.charAt(i));
                }
            }
        }
        text = value.toString();
        cursor = value.length();
    }

    static boolean allowed(char c) {
        return c >= 0x20 && !(c >= 0x7F && c < 0xA0) && c != '§' && !Character.isSurrogate(c);
    }

    public String value() {
        return text;
    }

    public boolean focused() {
        return focused;
    }

    public void setFocused(boolean focused) {
        this.focused = focused;
    }

    /** Replaces the text (for example to clear it) without calling {@code onChange}. */
    public void setValue(String s) {
        value.setLength(0);
        if (s != null) {
            for (int i = 0; i < s.length() && value.length() < maxLength; i++) {
                if (allowed(s.charAt(i))) {
                    value.append(s.charAt(i));
                }
            }
        }
        text = value.toString();
        cursor = value.length();
    }

    @Override
    public boolean mouseClicked(int mx, int my, int button) {
        focused = inside(mx, my);
        return focused;
    }

    public boolean charTyped(char c) {
        if (!focused || !allowed(c) || value.length() >= maxLength) {
            return false;
        }
        value.insert(cursor, c);
        cursor++;
        changed();
        return true;
    }

    /** Editing keys while focused: true if the key was taken. */
    public boolean keyPressed(UiKey key) {
        if (!focused) {
            return false;
        }
        switch (key) {
            case BACKSPACE:
                if (cursor > 0) {
                    value.deleteCharAt(cursor - 1);
                    cursor--;
                    changed();
                }
                return true;
            case DELETE:
                if (cursor < value.length()) {
                    value.deleteCharAt(cursor);
                    changed();
                }
                return true;
            case LEFT:
                cursor = Math.max(0, cursor - 1);
                return true;
            case RIGHT:
                cursor = Math.min(value.length(), cursor + 1);
                return true;
            case HOME:
                cursor = 0;
                return true;
            case END:
                cursor = value.length();
                return true;
            case ENTER:
                focused = false;
                return true;
            default:
                return false;
        }
    }

    private void changed() {
        text = value.toString();
        if (onChange != null) {
            onChange.accept(text);
        }
    }

    /** The text shown in the field after the last render (for tests). */
    String shownText() {
        return shown;
    }

    private int fieldX(Canvas c) {
        return label.isEmpty() ? x : x + w / 2;
    }

    @Override
    public void render(Canvas c, int mx, int my) {
        int fx = fieldX(c);
        int fw = x + w - fx;
        if (!label.isEmpty()) {
            c.text(fitted(c, label, w / 2 - 6), x + 4, y + (h - c.fontHeight()) / 2, TEXT, true);
        }
        c.fill(fx, y, fx + fw, y + h, focused ? ACCENT : BORDER);
        c.fill(fx + 1, y + 1, fx + fw - 1, y + h - 1, FIELD_BG);
        int avail = fw - 4;
        if (text != cachedFor || cursor != cachedCursor || avail != cachedWidth) {
            layout(c, avail);
        }
        int ty = y + (h - c.fontHeight()) / 2;
        if (text.isEmpty() && !focused) {
            c.text(fitted(c, placeholder, avail), fx + 2, ty, MUTED, false);
        } else {
            c.text(shown, fx + 2, ty, TEXT, false);
        }
        if (focused) {
            c.fill(fx + 2 + cursorX, ty - 1, fx + 3 + cursorX, ty + c.fontHeight(), TEXT);
        }
    }

    /** The longest tail of the text up to the cursor that fits, extended to the right while it fits. */
    private void layout(Canvas c, int avail) {
        int start = 0;
        while (start < cursor && c.textWidth(text.substring(start, cursor)) > avail) {
            start++;
        }
        int end = cursor;
        while (end < text.length() && c.textWidth(text.substring(start, end + 1)) <= avail) {
            end++;
        }
        shown = text.substring(start, end);
        cursorX = c.textWidth(text.substring(start, cursor));
        cachedFor = text;
        cachedCursor = cursor;
        cachedWidth = avail;
    }
}
