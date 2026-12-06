package io.github.clemensjl.hengst.mod.common.chat;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.WallClock;
import java.util.Arrays;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * Chat (feature 42): a time stamp before each new line, identical lines in a row stacked into one with a count, a
 * search bar above the open chat and a longer history. The adapters change only how the game's own chat shows lines;
 * chat text is foreign input and is only compared and shown, never executed, stored or used as a pattern.
 *
 * <p>Nothing of the chat is persisted: the query, the last line and the count live in memory only and are gone with
 * the game; only the five options are in the profile. Client thread.
 */
public final class ChatTweak extends VanillaTweak {
    public static final int NUMBER = 42;
    /** The longest search query; longer input is cut. */
    public static final int MAX_QUERY = 64;
    /** The highest count a stacked line shows. */
    public static final int MAX_COUNT = 9999;
    /** The game's own history length (the constant 100 in its chat classes). */
    public static final int GAME_HISTORY = 100;

    static final OptionSpec TIMESTAMPS = OptionSpec.toggle("timestamps", false);
    static final OptionSpec SECONDS = OptionSpec.toggle("seconds", false);
    static final OptionSpec STACK = OptionSpec.toggle("stack", true);
    static final OptionSpec SEARCH = OptionSpec.toggle("search", true);
    static final OptionSpec HISTORY = OptionSpec.intRange("history", 300, GAME_HISTORY, 1000);
    private static final List<OptionSpec> OPTIONS =
            Collections.unmodifiableList(Arrays.asList(TIMESTAMPS, SECONDS, STACK, SEARCH, HISTORY));

    private final WallClock clock;
    private boolean timestamps;
    private boolean seconds;
    private boolean stacking = true;
    private boolean searchBar = true;
    private int history = 300;
    private String lastLine;
    private int count;
    private String query = "";
    private int[] table = ChatText.searchTable("");
    private boolean refresh;

    public ChatTweak() {
        this(WallClock.SYSTEM);
    }

    public ChatTweak(WallClock clock) {
        super("chat", NUMBER, FeatureGroup.COMFORT, EnumSet.allOf(GameVersion.class));
        this.clock = clock;
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        timestamps = cfg.bool(TIMESTAMPS);
        seconds = cfg.bool(SECONDS);
        stacking = cfg.bool(STACK);
        searchBar = cfg.bool(SEARCH);
        history = cfg.integer(HISTORY);
    }

    @Override
    public void onGateChanged(boolean active) {
        resetStack();
        if (!query.isEmpty()) {
            query = "";
            table = ChatText.searchTable(query);
            refresh = true;
        }
    }

    /** The history length the game should keep: its own while off. Allocation free. */
    public int history(int game) {
        return active() ? history : game;
    }

    /** "[hh:mm] " or "[hh:mm:ss] " in local time, "" while off or without time stamps. Once per new line. */
    public String prefix() {
        if (!active() || !timestamps) {
            return "";
        }
        long utc = clock.currentTimeMillis();
        long local = utc + clock.offsetMillis(utc);
        long secOfDay = Math.floorMod(Math.floorDiv(local, 1000L), 86_400L);
        int h = (int) (secOfDay / 3600);
        int m = (int) (secOfDay / 60 % 60);
        int s = (int) (secOfDay % 60);
        char[] out = new char[seconds ? 11 : 8];
        out[0] = '[';
        two(out, 1, h);
        out[3] = ':';
        two(out, 4, m);
        int p = 6;
        if (seconds) {
            out[6] = ':';
            two(out, 7, s);
            p = 9;
        }
        out[p] = ']';
        out[p + 1] = ' ';
        return new String(out);
    }

    private static void two(char[] out, int at, int v) {
        out[at] = (char) ('0' + v / 10);
        out[at + 1] = (char) ('0' + v % 10);
    }

    /**
     * The count of this plain line: 1 for a new line, n if it is the n-th identical line in a row (the adapter then
     * replaces the previous one). Always 1 while off, without stacking and for an empty line.
     */
    public int stack(String plain) {
        if (!active() || !stacking || plain == null || plain.isEmpty()) {
            lastLine = null;
            count = 0;
            return 1;
        }
        if (plain.length() > ChatText.MAX_LINE) {
            plain = plain.substring(0, ChatText.MAX_LINE); // compared and kept only up to the line limit
        }
        if (plain.equals(lastLine)) {
            count = Math.min(MAX_COUNT, count + 1);
        } else {
            lastLine = plain;
            count = 1;
        }
        return count;
    }

    /** Forgets the last line, so the next one starts a new count (chat cleared, world left). */
    public void resetStack() {
        lastLine = null;
        count = 0;
    }

    /** " (xN)", appended to a stacked line. */
    public static String countSuffix(int n) {
        return " (x" + n + ")";
    }

    /** Whether the search bar is shown above the open chat. */
    public boolean searchBar() {
        return active() && searchBar;
    }

    /**
     * Sets the query from the search bar: cleaned, lower case (character by character), at most {@link #MAX_QUERY}.
     * True if it changed; the shown lines are then rebuilt in the next tick ({@link #takeRefresh}).
     */
    public boolean setQuery(String raw) {
        String c = ChatText.clean(raw, MAX_QUERY);
        char[] lower = new char[c.length()];
        for (int i = 0; i < lower.length; i++) {
            lower[i] = Character.toLowerCase(c.charAt(i));
        }
        String q = new String(lower);
        if (q.equals(query)) {
            return false;
        }
        query = q;
        table = ChatText.searchTable(q);
        refresh = true;
        return true;
    }

    /**
     * True once after the query changed (also when a lock or switch-off cleared it): the adapter then rebuilds the
     * shown lines, at most once per tick however many keys were typed.
     */
    public boolean takeRefresh() {
        boolean r = refresh;
        refresh = false;
        return r;
    }

    public String query() {
        return query;
    }

    /**
     * Whether a plain line is shown under the current query: a literal, case-insensitive contains within the line's
     * first {@link ChatText#MAX_LINE} characters, each read once. No allocation.
     */
    public boolean shown(String plain) {
        if (!active() || !searchBar || query.isEmpty()) {
            return true;
        }
        return plain != null && ChatText.containsLower(plain, query, table);
    }
}
