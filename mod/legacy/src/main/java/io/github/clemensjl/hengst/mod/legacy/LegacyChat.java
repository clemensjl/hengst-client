package io.github.clemensjl.hengst.mod.legacy;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.chat.AutoTextFeature;
import io.github.clemensjl.hengst.mod.common.chat.ChatText;
import io.github.clemensjl.hengst.mod.common.chat.ChatTweak;
import io.github.clemensjl.hengst.mod.common.chat.NametagTweak;
import io.github.clemensjl.hengst.mod.common.chat.NickHiderTweak;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gui.hud.ChatHud;
import net.minecraft.client.gui.widget.TextFieldWidget;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.player.ClientPlayerEntity;
import net.minecraft.text.LiteralText;
import net.minecraft.text.Style;
import net.minecraft.text.Text;
import net.minecraft.util.Formatting;

/**
 * M6 on 1.8.9: chat (42), auto text (46), own nametag (35) and nick hider (47). The mixins ({@code ChatHudMixin},
 * {@code ChatScreenMixin}, {@code ClientPlayNetworkHandlerMixin}, {@code LivingEntityRendererMixin},
 * {@code PlayerListHudNamesMixin}) check {@link HengstLegacyMod#ENABLED} and the feature bit first and call in here.
 *
 * <p>Foreign text (chat lines, names from the server) is only read: its plain form goes to literal compares in the
 * core ({@link ChatText}), and its parts are copied with the own name replaced. Nothing of it is stored beyond the last
 * decorated line (an identity for stacking), used as a pattern, path, command or format string, or sent. The only
 * thing sent is the player's own option text through {@link LegacyPlatform#sendChat}, decided by the core.
 *
 * <p>Client thread only.
 */
public final class LegacyChat {
    /** The chat mixin's own methods, through the interface the mixin implements. */
    public interface ChatAccess {
        /** Rebuilds the shown lines from the stored ones (the game's {@code ChatHud.reset}). */
        void hengst$refresh();

        /**
         * Removes the newest stored line if it is exactly {@code line}, and its wrapped lines from the shown ones if
         * they are the newest shown (no rebuild of the rest); true if the stored line was removed.
         */
        boolean hengst$dropNewest(Text line);
    }

    private static final int SEARCH_ID = 0x48C6;
    private static final int SEARCH_WIDTH = 150;
    private static final int SEARCH_HEIGHT = 12;

    // The last line this class decorated: the stored line a stacked repeat replaces. Compared by identity only.
    private static Text lastLine;

    private LegacyChat() {}

    /** The own account name (the session's). */
    public static String ownName() {
        return MinecraftClient.getInstance().getSession().getUsername();
    }

    // ---- 42 chat ----

    /** The game's history length (its constant 100) or the tweak's. */
    public static int history(HengstCore core, int game) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(ChatTweak.NUMBER)) {
            return game;
        }
        return core.chatTweak().history(game);
    }

    /**
     * A new chat line as the chat stores it: the own name replaced (47), then time stamp and stack count (42). A
     * repeat of the line before replaces it: the previous stored line and its shown lines are removed, nothing else
     * is rebuilt. The same text while both tweaks are off. {@code chat} may be null.
     */
    public static Text decorate(HengstCore core, ChatAccess chat, Text msg, String ownName) {
        if (!HengstLegacyMod.ENABLED || msg == null) {
            return msg;
        }
        Text out = msg;
        if (FeatureState.on(NickHiderTweak.NUMBER)) {
            NickHiderTweak nick = core.nickHider();
            if (nick.inChat()) {
                out = replaceName(out, ownName, nick.nick());
            }
        }
        if (!FeatureState.on(ChatTweak.NUMBER)) {
            return out;
        }
        ChatTweak tweak = core.chatTweak();
        String prefix = tweak.prefix();
        int count = tweak.stack(plainOf(msg));
        if (count > 1 && chat != null && lastLine != null) {
            chat.hengst$dropNewest(lastLine);
        }
        if (prefix.isEmpty() && count == 1) {
            lastLine = out;
            return out;
        }
        Text line = new LiteralText("");
        if (!prefix.isEmpty()) {
            line.append(new LiteralText(prefix).setStyle(new Style().setFormatting(Formatting.GRAY)));
        }
        // A copy: appending sets the part's style parent, the caller's text stays as it was.
        line.append(out == msg ? msg.copy() : out);
        if (count > 1) {
            line.append(new LiteralText(ChatTweak.countSuffix(count)).setStyle(new Style().setFormatting(Formatting.GRAY)));
        }
        lastLine = line;
        return line;
    }

    /** From the chat mixin: {@link #decorate} for the running game, fenced; a failure keeps the line as it came. */
    public static Text onAddMessage(ChatAccess chat, Text msg) {
        try {
            return decorate(HengstLegacyMod.core(), chat, msg, ownName());
        } catch (RuntimeException | LinkageError e) {
            HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
            return msg;
        }
    }

    /** The chat was cleared: the next line starts a new count. */
    public static void onClear(HengstCore core) {
        lastLine = null;
        core.chatTweak().resetStack();
    }

    /** Whether a line is shown under the current search query; true while the tweak is off or without a query. */
    public static boolean shown(HengstCore core, Text line) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(ChatTweak.NUMBER)) {
            return true;
        }
        ChatTweak tweak = core.chatTweak();
        return tweak.query().isEmpty() || tweak.shown(plainOf(line));
    }

    /** From the chat screen's search bar: sets the query; the shown lines are rebuilt in the next tick. */
    public static void onQuery(HengstCore core, String text) {
        if (!HengstLegacyMod.ENABLED) {
            return;
        }
        try {
            core.chatTweak().setQuery(text);
        } catch (RuntimeException | LinkageError e) {
            HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
        }
    }

    /** Once per client tick: rebuilds the shown lines if the query changed since (at most once per tick). */
    public static void tick(HengstCore core, ChatAccess chat) {
        if (core.chatTweak().takeRefresh() && chat != null) {
            chat.hengst$refresh();
        }
    }

    /** {@link #tick} for the running game, from the client tick (which is fenced). */
    static void onTick(HengstCore core, MinecraftClient client) {
        ChatHud chat = client == null || client.inGameHud == null ? null : client.inGameHud.getChatHud();
        tick(core, chat instanceof ChatAccess ? (ChatAccess) chat : null);
    }

    /** The text a new search field starts with: the active query, so field and filter agree after a rebuild. */
    public static String searchText(HengstCore core) {
        return core.chatTweak().query();
    }

    /**
     * The plain text of a line, read part by part only up to {@link ChatText#MAX_LINE} characters, without formatting
     * codes and control characters. What the chat tweak compares and searches.
     */
    public static String plainOf(Text line) {
        if (line == null) {
            return "";
        }
        StringBuilder sb = new StringBuilder();
        for (Text part : line) {
            String s = part.computeValue();
            int room = ChatText.MAX_LINE - sb.length();
            if (s.length() >= room) {
                sb.append(s, 0, room);
                break;
            }
            sb.append(s);
        }
        return ChatText.plain(sb.toString());
    }

    // ---- from the chat mixins (each checks ENABLED first); fenced, a failure acts as the game ----

    /** {@link #history} for the running game; a failure keeps the game's length. */
    public static int onHistory(int game) {
        try {
            return history(HengstLegacyMod.core(), game);
        } catch (RuntimeException | LinkageError e) {
            HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
            return game;
        }
    }

    /** {@link #shown} for the running game; a failure shows the line. */
    public static boolean onShown(Text line) {
        try {
            return shown(HengstLegacyMod.core(), line);
        } catch (RuntimeException | LinkageError e) {
            HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
            return true;
        }
    }

    /** {@link #onClear} for the running game; a failure changes nothing. */
    public static void onCleared() {
        try {
            onClear(HengstLegacyMod.core());
        } catch (RuntimeException | LinkageError e) {
            HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
        }
    }

    /** The search field for a (re)initialised chat screen, or null (no search bar, or a failure). */
    public static TextFieldWidget onSearchInit(TextRenderer font, int screenHeight) {
        try {
            HengstCore core = HengstLegacyMod.core();
            if (!searchBar(core)) {
                return null;
            }
            TextFieldWidget field = searchField(font, screenHeight);
            // A rebuilt screen (window resized) gets a new field: it shows the query that still filters.
            field.setText(searchText(core));
            return field;
        } catch (RuntimeException | LinkageError e) {
            HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
            return null;
        }
    }

    /** {@link #drawSearch} for the running game; a failure draws nothing more. */
    public static void onSearchRender(TextFieldWidget field, TextRenderer font) {
        try {
            drawSearch(HengstLegacyMod.core(), field, font);
        } catch (RuntimeException | LinkageError e) {
            HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
        }
    }

    /** Whether the open chat gets the search bar. */
    public static boolean searchBar(HengstCore core) {
        return HengstLegacyMod.ENABLED && FeatureState.on(ChatTweak.NUMBER) && core.chatTweak().searchBar();
    }

    /**
     * The search field above the shown chat lines: left aligned, at most {@link ChatTweak#MAX_QUERY} characters, not
     * focused (the chat input keeps the focus until the field is clicked).
     */
    public static TextFieldWidget searchField(TextRenderer font, int screenHeight) {
        ChatHud chat = MinecraftClient.getInstance().inGameHud.getChatHud();
        int lines = (int) Math.ceil(chat.getVisibleLineCount() * 9 * chat.getChatScale());
        int y = Math.max(2, screenHeight - 48 - lines - SEARCH_HEIGHT - 2);
        TextFieldWidget field = new TextFieldWidget(SEARCH_ID, font, 4, y, SEARCH_WIDTH, SEARCH_HEIGHT);
        field.setMaxLength(ChatTweak.MAX_QUERY);
        field.setFocused(false);
        return field;
    }

    /** Draws the search field, with its hint while it is empty and not focused. */
    public static void drawSearch(HengstCore core, TextFieldWidget field, TextRenderer font) {
        field.render();
        if (!field.isFocused() && field.getText().isEmpty()) {
            font.drawWithShadow(core.text("hengst.chat.search"), field.x + 4, field.y + (SEARCH_HEIGHT - 8) / 2,
                    0x808080);
        }
    }

    // ---- 46 auto text ----

    /** A chat line from the server (not the action bar): goes to AutoGG. */
    public static void onServerLine(HengstCore core, Text message) {
        if (message == null || !FeatureState.on(AutoTextFeature.NUMBER)) {
            return;
        }
        core.onServerChat(plainOf(message));
    }

    // ---- 47 nick hider, 35 nametags ----

    /**
     * The text with every whole occurrence of {@code name} replaced ({@link ChatText#replaceNameAcross}: any case,
     * also split across parts as in a gradient name, also through formatting codes inside the name), each part keeping
     * its resolved style (colour, click and hover); the nick takes the style of the name's first letter. The parts are
     * the ones the game itself iterates for {@code asUnformattedString}. The same text if the name is not a valid
     * account name or nothing matched. Linear in the line's length.
     */
    public static Text replaceName(Text msg, String name, String with) {
        if (msg == null || !ChatText.validName(name) || with == null) {
            return msg;
        }
        java.util.List<Text> parts = new java.util.ArrayList<Text>();
        for (Text part : msg) {
            parts.add(part);
        }
        String[] texts = new String[parts.size()];
        for (int i = 0; i < texts.length; i++) {
            texts[i] = parts.get(i).computeValue();
        }
        String[] replaced = ChatText.replaceNameAcross(texts, name, with);
        if (replaced == null) {
            return msg;
        }
        Text out = new LiteralText("");
        for (int i = 0; i < replaced.length; i++) {
            if (!replaced[i].isEmpty()) {
                out.append(new LiteralText(replaced[i]).setStyle(parts.get(i).getStyle().deepCopy()));
            }
        }
        return out;
    }

    /**
     * The tab list name of an entry: the nick for the own entry while 47 shows it there. The game builds the string
     * anew each frame; the core caches by content, so a steady frame allocates nothing.
     */
    public static String tabName(HengstCore core, String shown, boolean own, String ownName) {
        if (!own || !HengstLegacyMod.ENABLED || !FeatureState.on(NickHiderTweak.NUMBER)) {
            return shown;
        }
        return core.nickHider().tab(shown, ownName);
    }

    /** The nametag text of an entity: the nick for the own player while 47 shows it there. Cached by content. */
    public static String nametag(HengstCore core, String shown, boolean own, String ownName) {
        if (!own || !HengstLegacyMod.ENABLED || !FeatureState.on(NickHiderTweak.NUMBER)) {
            return shown;
        }
        return core.nickHider().nametag(shown, ownName);
    }

    /**
     * Whether a nametag is drawn: the game's answer, or for the own player while 35 is on, yes in third person
     * ({@code perspective} 1 or 2) when not invisible and the HUD is shown.
     */
    public static boolean showOwnName(HengstCore core, boolean vanilla, boolean ownPlayer, int perspective,
            boolean invisible, boolean hudHidden) {
        if (vanilla) {
            return true;
        }
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(NametagTweak.NUMBER) || !core.nametagTweak().showOwn()) {
            return false;
        }
        return ownPlayer && perspective != 0 && !invisible && !hudHidden;
    }

    // ---- from the name mixins (each checks ENABLED and the feature bit first); fenced, a failure changes nothing ----

    /** LivingEntityRenderer.hasLabel returned false: true to draw the own nametag anyway (35). */
    public static boolean onHasLabel(LivingEntity entity) {
        try {
            MinecraftClient mc = MinecraftClient.getInstance();
            boolean own = entity != null && entity == mc.player;
            return own && showOwnName(HengstLegacyMod.core(), false, true, mc.options.perspective,
                    entity.isInvisible(), mc.options.hudHidden);
        } catch (RuntimeException | LinkageError e) {
            HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
            return false;
        }
    }

    /** The nametag text the label renderer draws: the nick for the own player (47). */
    public static String onLabel(LivingEntity entity, String shown) {
        try {
            MinecraftClient mc = MinecraftClient.getInstance();
            boolean own = entity != null && entity == mc.player;
            return own ? nametag(HengstLegacyMod.core(), shown, true, ownName()) : shown;
        } catch (RuntimeException | LinkageError e) {
            HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
            return shown;
        }
    }

    /** PlayerListHud.getPlayerName: the nick on the own entry (47), matched by the own player's profile UUID. */
    public static String onTabName(PlayerListEntry entry, String shown) {
        try {
            ClientPlayerEntity player = MinecraftClient.getInstance().player;
            boolean own = player != null && entry != null && entry.getProfile().getId() != null
                    && entry.getProfile().getId().equals(player.getGameProfile().getId());
            return own ? tabName(HengstLegacyMod.core(), shown, true, ownName()) : shown;
        } catch (RuntimeException | LinkageError e) {
            HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
            return shown;
        }
    }
}
