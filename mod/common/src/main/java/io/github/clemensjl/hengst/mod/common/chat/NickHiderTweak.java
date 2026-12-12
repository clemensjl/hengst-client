package io.github.clemensjl.hengst.mod.common.chat;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Arrays;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * Nick hider (feature 47): the player's own name is shown as a nick of their choice in chat, in the tab list and on
 * their own nametag. Only the local display changes; nothing is sent. The nick is cleaned (no formatting codes or
 * control characters) and at most 16 characters; an empty nick is {@code "You"}. The own name is replaced only as a
 * whole word and only if it is a valid player name ({@link ChatText#replaceName}).
 *
 * <p>The chat query answers the very string it was given when nothing is replaced. The tab and nametag queries run
 * every frame and keep their last answer, compared by content: they allocate only when the shown name, the own name,
 * the nick or a setting changes; the chat query once per new line.
 */
public final class NickHiderTweak extends VanillaTweak {
    public static final int NUMBER = 47;
    public static final int MAX_NICK = 16;
    static final String DEFAULT_NICK = "You";
    static final OptionSpec NICK = OptionSpec.text("nick", DEFAULT_NICK, MAX_NICK);
    static final OptionSpec CHAT = OptionSpec.toggle("chat", true);
    static final OptionSpec TAB = OptionSpec.toggle("tab", true);
    static final OptionSpec NAMETAG = OptionSpec.toggle("nametag", true);
    private static final List<OptionSpec> OPTIONS =
            Collections.unmodifiableList(Arrays.asList(NICK, CHAT, TAB, NAMETAG));

    private String nick = DEFAULT_NICK;
    private boolean chat = true;
    private boolean tab = true;
    private boolean nametag = true;
    // The last replacement per place (tab list, nametag), compared by content; see Memo.
    private final Memo tabMemo = new Memo();
    private final Memo tagMemo = new Memo();

    public NickHiderTweak() {
        super("nick_hider", NUMBER, FeatureGroup.VISUAL, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        String n = NICK.coerceText(cfg.option(NICK));
        nick = n.isEmpty() ? DEFAULT_NICK : n;
        chat = cfg.bool(CHAT);
        tab = cfg.bool(TAB);
        nametag = cfg.bool(NAMETAG);
        tabMemo.clear();
        tagMemo.clear();
    }

    public String nick() {
        return nick;
    }

    public boolean inChat() {
        return active() && chat;
    }

    public boolean inTab() {
        return active() && tab;
    }

    public boolean inNametag() {
        return active() && nametag;
    }

    /** A chat line (plain or with formatting codes) with the own name replaced; the same string if off or unchanged. */
    public String chat(String line, String ownName) {
        return inChat() ? ChatText.replaceName(line, ownName, nick) : line;
    }

    /** Builds the replaced form of a shown name (a string on 1.8.9, a styled component on the modern versions). */
    public interface Replacer<T> {
        T replace(T shown, String ownName, String nick);
    }

    private static final Replacer<String> STRING = ChatText::replaceName;

    /** A tab list name (1.8.9: a formatted string); cached by content like {@link #tab(Object, String, Replacer)}. */
    public String tab(String shown, String ownName) {
        return tab(shown, ownName, STRING);
    }

    /** A nametag text (1.8.9: a formatted string); cached by content. */
    public String nametag(String shown, String ownName) {
        return nametag(shown, ownName, STRING);
    }

    /**
     * A tab list name. The game builds it anew in every frame; an equal one (by {@code equals}: text and style) with the
     * same own name, nick and replacer is answered with the result built before, so a steady frame allocates nothing.
     * The same object if off. {@code replacer} must be a constant (a method reference without captured state).
     */
    public <T> T tab(T shown, String ownName, Replacer<T> replacer) {
        return inTab() ? tabMemo.get(shown, ownName, nick, replacer) : shown;
    }

    /** A nametag text; cached by content like {@link #tab(Object, String, Replacer)}. */
    public <T> T nametag(T shown, String ownName, Replacer<T> replacer) {
        return inNametag() ? tagMemo.get(shown, ownName, nick, replacer) : shown;
    }

    /** Switched off, locked or unsupported: the cache lets go of the real name. */
    @Override
    public void onGateChanged(boolean active) {
        tabMemo.clear();
        tagMemo.clear();
    }

    /** For tests: whether a cache still holds a shown name. */
    boolean holdsAName() {
        return tabMemo.in != null || tagMemo.in != null;
    }

    /**
     * The last replacement of one place (one entry: only the own entry asks, so nothing a server sends can make it
     * grow). Compared by content, never by reference, and the answer is a pure function of (shown, own name, nick,
     * replacer), all part of the key: an answer is never one for another name. The key is the game's freshly built
     * name, which nothing changes after the call. Emptied on every configuration pass and gate flip. Client thread.
     */
    private static final class Memo {
        private Object in;
        private String name;
        private String nick;
        private Replacer<?> replacer;
        private Object out;

        @SuppressWarnings("unchecked")
        <T> T get(T shown, String ownName, String nickName, Replacer<T> r) {
            if (shown == null) {
                return null;
            }
            if (out == null || r != replacer || !nickName.equals(nick) || !same(ownName, name) || !shown.equals(in)) {
                T built = r.replace(shown, ownName, nickName);
                in = shown;
                name = ownName;
                nick = nickName;
                replacer = r;
                out = built;
            }
            return (T) out;
        }

        private static boolean same(String a, String b) {
            return a == null ? b == null : a.equals(b);
        }

        void clear() {
            in = null;
            name = null;
            nick = null;
            replacer = null;
            out = null;
        }
    }
}
