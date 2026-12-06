package io.github.clemensjl.hengst.mod.common.chat;

/**
 * Text from other players and the server (chat lines, names), and text the player types for the mod to send or show.
 * Everything here is literal: no method treats its input as a pattern, a format string, a path or a command, and every
 * result is bounded. Formatting codes are a section sign and the character after it; control characters are C0, DEL
 * and C1. Pure functions, any thread.
 */
public final class ChatText {
    /** The longest plain line the mod looks at; the rest of a longer line is ignored. */
    public static final int MAX_LINE = 4096;
    /** Player names: 1 to 16 of {@code A-Z a-z 0-9 _}. */
    static final int MAX_NAME = 16;
    private static final char SECTION = '§';

    private ChatText() {}

    /** C0, DEL and C1 control characters. */
    static boolean isControl(char c) {
        return c < 0x20 || (c >= 0x7F && c < 0xA0);
    }

    /**
     * The line without formatting codes and control characters, at most {@link #MAX_LINE} characters; "" for null.
     * A line that needs no change is returned as it is (no allocation).
     */
    public static String plain(String s) {
        if (s == null) {
            return "";
        }
        if (s.length() <= MAX_LINE && isPlain(s)) {
            return s;
        }
        StringBuilder sb = new StringBuilder(Math.min(s.length(), MAX_LINE));
        for (int i = 0; i < s.length() && sb.length() < MAX_LINE; i++) {
            char c = s.charAt(i);
            if (c == SECTION) {
                i++;
            } else if (!isControl(c)) {
                sb.append(c);
            }
        }
        return sb.toString();
    }

    private static boolean isPlain(String s) {
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c == SECTION || isControl(c)) {
                return false;
            }
        }
        return true;
    }

    /**
     * Text the mod sends or stores for the player: formatting codes, control characters and lone surrogates removed,
     * trimmed, at most {@code max} characters (a surrogate pair is never cut in half); "" for null.
     */
    public static String clean(String s, int max) {
        if (s == null || max <= 0) {
            return "";
        }
        StringBuilder sb = new StringBuilder(Math.min(s.length(), max + 1));
        // Characters beyond this cannot reach the result after trimming: a bound on the work for huge input.
        int limit = (int) Math.min(s.length(), 4L * max + 64);
        for (int i = 0; i < limit; i++) {
            char c = s.charAt(i);
            if (c == SECTION) {
                i++;
            } else if (Character.isHighSurrogate(c)) {
                if (i + 1 < s.length() && Character.isLowSurrogate(s.charAt(i + 1))) {
                    sb.append(c).append(s.charAt(i + 1));
                    i++;
                }
            } else if (!isControl(c) && !Character.isLowSurrogate(c)) {
                sb.append(c);
            }
        }
        String t = sb.toString().trim();
        if (t.length() <= max) {
            return t;
        }
        int end = max;
        if (Character.isHighSurrogate(t.charAt(end - 1))) {
            end--;
        }
        return t.substring(0, end).trim();
    }

    /** Whether {@code hay} contains {@code lowerNeedle} (already lower case), ignoring case. Literal, no allocation. */
    public static boolean containsIgnoreCase(String hay, String lowerNeedle) {
        if (lowerNeedle == null || lowerNeedle.isEmpty()) {
            return true;
        }
        if (hay == null) {
            return false;
        }
        int n = lowerNeedle.length();
        for (int i = 0; i + n <= hay.length(); i++) {
            if (hay.regionMatches(true, i, lowerNeedle, 0, n)) {
                return true;
            }
        }
        return false;
    }

    /** 1 to 16 of {@code A-Z a-z 0-9 _}: a name that can be compared character by character. */
    public static boolean validName(String name) {
        if (name == null || name.isEmpty() || name.length() > MAX_NAME) {
            return false;
        }
        for (int i = 0; i < name.length(); i++) {
            if (!nameChar(name.charAt(i))) {
                return false;
            }
        }
        return true;
    }

    private static boolean nameChar(char c) {
        return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9') || c == '_';
    }

    /**
     * Every whole occurrence of the name (case sensitive; a neighbour that is not a name character, or a formatting
     * code right before it, bounds it) replaced by {@code with}. The same string if the name is not valid, {@code with}
     * is null or nothing matched; the result is at most {@link #MAX_LINE} characters. Null stays null.
     */
    public static String replaceName(String text, String name, String with) {
        if (text == null || with == null || !validName(name)) {
            return text;
        }
        int at = find(text, name, 0);
        if (at < 0) {
            return text;
        }
        StringBuilder sb = new StringBuilder(Math.min(MAX_LINE, text.length() + 16));
        int from = 0;
        while (at >= 0 && sb.length() < MAX_LINE) {
            sb.append(text, from, at).append(with);
            from = at + name.length();
            at = find(text, name, from);
        }
        if (sb.length() < MAX_LINE) {
            sb.append(text, from, Math.min(text.length(), from + MAX_LINE - sb.length()));
        }
        return sb.length() > MAX_LINE ? sb.substring(0, MAX_LINE) : sb.toString();
    }

    private static int find(String text, String name, int from) {
        int i = text.indexOf(name, from);
        while (i >= 0) {
            int end = i + name.length();
            boolean before = i == 0 || !nameChar(text.charAt(i - 1)) || (i >= 2 && text.charAt(i - 2) == SECTION);
            boolean after = end == text.length() || !nameChar(text.charAt(end));
            if (before && after) {
                return i;
            }
            i = text.indexOf(name, i + 1);
        }
        return -1;
    }
}
