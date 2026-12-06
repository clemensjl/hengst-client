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
 * <p>The queries answer the very string they were given when nothing is replaced, so a caller can cache by reference.
 * The tab and nametag queries allocate only when the shown name changes; the chat query once per new line.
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
    // The last replacement per place: (input, own name) -> output, compared by reference.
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

    /** A tab list name; cached by reference, so a frame that asks again allocates nothing. */
    public String tab(String shown, String ownName) {
        return inTab() ? tabMemo.get(shown, ownName, nick) : shown;
    }

    /** A nametag text; cached by reference like {@link #tab}. */
    public String nametag(String shown, String ownName) {
        return inNametag() ? tagMemo.get(shown, ownName, nick) : shown;
    }

    private static final class Memo {
        private String in;
        private String name;
        private String out;

        String get(String shown, String ownName, String nick) {
            if (shown != in || ownName != name || out == null) {
                in = shown;
                name = ownName;
                out = ChatText.replaceName(shown, ownName, nick);
            }
            return out;
        }

        void clear() {
            in = null;
            name = null;
            out = null;
        }
    }
}
