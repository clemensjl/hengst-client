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
     * Text the mod sends or stores for the player: formatting codes, control characters, lone surrogates and invisible
     * or direction characters ({@link #isInvisible}) removed, white space and Unicode spaces trimmed at both ends, at
     * most {@code max} characters (a surrogate pair is never cut in half); "" for null.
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
            } else if (!isControl(c) && !Character.isLowSurrogate(c) && !isInvisible(c)) {
                sb.append(c);
            }
        }
        String t = trim(sb.toString());
        if (t.length() <= max) {
            return t;
        }
        int end = max;
        if (Character.isHighSurrogate(t.charAt(end - 1))) {
            end--;
        }
        return trim(t.substring(0, end));
    }

    /** Without white space and Unicode spaces (U+3000, no-break spaces) at both ends. */
    private static String trim(String s) {
        int a = 0;
        int b = s.length();
        while (a < b && isSpace(s.charAt(a))) {
            a++;
        }
        while (b > a && isSpace(s.charAt(b - 1))) {
            b--;
        }
        return s.substring(a, b);
    }

    private static boolean isSpace(char c) {
        return c <= ' ' || Character.isWhitespace(c) || Character.isSpaceChar(c);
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
     * Every whole occurrence of the name replaced by {@code with}: ignoring case (account names are unique ignoring
     * case), through formatting codes inside the name (they stay after the nick), bounded by a neighbour that is not a
     * name character or a formatting code before it ({@link #findName}). A digit or underscore right after it makes
     * another account name and is not replaced. The same string if the name is not valid, {@code with} is null or
     * nothing matched (then nothing is allocated); the result is at most {@link #MAX_LINE} characters. Null stays null.
     */
    public static String replaceName(String text, String name, String with) {
        if (text == null || with == null || !validName(name)) {
            return text;
        }
        int[] ranges = findName(text, name);
        if (ranges.length == 0) {
            return text;
        }
        String out = apply(new String[] {text}, text, ranges, with)[0];
        return out.length() > MAX_LINE ? out.substring(0, MAX_LINE) : out;
    }

    /**
     * The name replaced across the parts of one line (the segments of a styled line, each with its own style), as
     * {@link #replaceName} does it on the joined text: a name split over parts (a gradient: one part per letter) is
     * found too. The nick goes into the part where the name starts; the name's other characters are removed from their
     * parts, formatting codes inside the name stay. Null if nothing matched, the name is not valid or {@code with} is
     * null; else one string per part. Linear in the line's length.
     */
    public static String[] replaceNameAcross(String[] parts, String name, String with) {
        if (parts == null || with == null || !validName(name)) {
            return null;
        }
        StringBuilder all = new StringBuilder();
        for (String p : parts) {
            all.append(p == null ? "" : p);
        }
        int[] ranges = findName(all, name);
        return ranges.length == 0 ? null : apply(parts, all, ranges, with);
    }

    private static String[] apply(String[] parts, CharSequence all, int[] ranges, String with) {
        String[] out = new String[parts.length];
        int r = 0;
        int pos = 0;
        for (int i = 0; i < parts.length; i++) {
            String p = parts[i] == null ? "" : parts[i];
            StringBuilder sb = new StringBuilder(p.length() + with.length());
            for (int j = 0; j < p.length(); j++, pos++) {
                while (r < ranges.length && ranges[r + 1] <= pos) {
                    r += 2;
                }
                char c = p.charAt(j);
                if (r < ranges.length && pos >= ranges[r]) {
                    if (pos == ranges[r]) {
                        sb.append(with);
                    } else if (c == SECTION || (all.charAt(pos - 1) == SECTION)) {
                        sb.append(c); // a formatting code inside the name keeps its effect on what follows
                    }
                    continue;
                }
                sb.append(c);
            }
            out[i] = sb.toString();
        }
        return out;
    }

    /**
     * Start and end (exclusive) of every whole occurrence of the name in the text, as pairs: letters compared ignoring
     * case (ASCII, the only letters of a valid name), formatting codes inside the name skipped. Whole means: on the
     * text without formatting codes, the character before it is not a name character and the character after it is
     * not a name character (a code is no boundary: "X§cSteve" and "Steve§c1" are other names). A valid name is
     * expected. Linear: each start position reads at most the name's characters plus the formatting codes between
     * them, and only a match followed directly by codes reads those codes once more.
     */
    static int[] findName(CharSequence text, String name) {
        int n = text.length();
        int m = name.length();
        int[] out = NONE;
        int count = 0;
        char prev = 0;       // the visible character before i (formatting codes skipped)
        boolean code = false; // the character at i is the code letter after a section sign
        for (int i = 0; i < n; i++) {
            char c = text.charAt(i);
            if (code) {
                code = false;
                continue;
            }
            if (c == SECTION) {
                code = true;
                continue;
            }
            if (!nameChar(prev) && lower(c) == lower(name.charAt(0))) {
                int j = i + 1;
                int k = 1;
                while (k < m && j < n) {
                    char d = text.charAt(j);
                    if (d == SECTION) {
                        j += 2;
                    } else if (lower(d) == lower(name.charAt(k))) {
                        j++;
                        k++;
                    } else {
                        break;
                    }
                }
                int after = j;
                while (k == m && after + 1 < n && text.charAt(after) == SECTION) {
                    after += 2; // codes right after the name: the boundary is the next visible character
                }
                if (k == m && (after >= n || text.charAt(after) == SECTION || !nameChar(text.charAt(after)))) {
                    if (count + 2 > out.length) {
                        out = java.util.Arrays.copyOf(out, Math.max(8, out.length * 2));
                    }
                    out[count++] = i;
                    out[count++] = Math.min(j, n);
                    i = j - 1;
                    prev = text.charAt(i);
                    continue;
                }
            }
            prev = c;
        }
        return count == out.length ? out : java.util.Arrays.copyOf(out, count);
    }

    private static final int[] NONE = new int[0];

    private static char lower(char c) {
        return c >= 'A' && c <= 'Z' ? (char) (c + 32) : c;
    }

    /** Zero width, joiners and direction controls: U+200B to U+200F, U+202A to U+202E, U+2060 to U+2069, U+FEFF. */
    static boolean isInvisible(char c) {
        return (c >= 0x200B && c <= 0x200F) || (c >= 0x202A && c <= 0x202E) || (c >= 0x2060 && c <= 0x2069)
                || c == 0xFEFF;
    }

    private static boolean isBlank(char c) {
        return Character.isWhitespace(c) || Character.isSpaceChar(c) || isInvisible(c) || isControl(c);
    }

    /**
     * Whether the game or a server could take the text as a command: after any leading white space, Unicode space,
     * control, invisible or direction character, a slash ({@code /} or the full-width U+FF0F) comes first. A server
     * may strip such characters before it looks for the slash. False for null and blank text.
     */
    public static boolean looksLikeCommand(String s) {
        if (s == null) {
            return false;
        }
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (!isBlank(c)) {
                return c == '/' || c == '／';
            }
        }
        return false;
    }

    /** The table for {@link #containsLower}: built once per query. */
    static int[] searchTable(String lowerNeedle) {
        int m = lowerNeedle.length();
        int[] fail = new int[m + 1];
        fail[0] = -1;
        int k = -1;
        for (int i = 0; i < m; i++) {
            while (k >= 0 && lowerNeedle.charAt(k) != lowerNeedle.charAt(i)) {
                k = fail[k];
            }
            k++;
            fail[i + 1] = k;
        }
        return fail;
    }

    /**
     * Whether the first {@link #MAX_LINE} characters of {@code hay} contain {@code lowerNeedle} (each character lower
     * case), each character of {@code hay} lower-cased on its own. Literal, allocation free, and linear: every
     * character is read at most once (Knuth-Morris-Pratt with {@link #searchTable}).
     */
    static boolean containsLower(CharSequence hay, String lowerNeedle, int[] table) {
        int m = lowerNeedle.length();
        if (m == 0) {
            return true;
        }
        int n = Math.min(hay.length(), MAX_LINE);
        int k = 0;
        for (int i = 0; i < n; i++) {
            char c = Character.toLowerCase(hay.charAt(i));
            while (k >= 0 && lowerNeedle.charAt(k) != c) {
                k = table[k];
            }
            k++;
            if (k == m) {
                return true;
            }
        }
        return false;
    }
}
