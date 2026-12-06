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
        /** Removes the newest stored line if it is exactly {@code line}; true if it did. */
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
     * repeat of the line before replaces it: the previous stored line is removed and the shown lines are rebuilt
     * ({@code ChatHud.reset}, bounded by the history length). The same text while both tweaks are off. {@code chat}
     * may be null.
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
        int count = tweak.stack(ChatText.plain(msg.asUnformattedString()));
        if (count > 1 && chat != null && lastLine != null && chat.hengst$dropNewest(lastLine)) {
            ((ChatHud) chat).reset();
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
        return tweak.query().isEmpty() || tweak.shown(ChatText.plain(line.asUnformattedString()));
    }

    /** From the chat screen's search bar: sets the query and rebuilds the shown lines if it changed. */
    public static void onQuery(HengstCore core, String text) {
        if (!HengstLegacyMod.ENABLED) {
            return;
        }
        try {
            if (core.chatTweak().setQuery(text)) {
                MinecraftClient.getInstance().inGameHud.getChatHud().reset();
            }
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
        core.onServerChat(message.asUnformattedString());
    }

    // ---- 47 nick hider, 35 nametags ----

    /**
     * The text with every whole occurrence of {@code name} in its parts replaced, each part keeping its resolved style
     * (colour, click and hover). The parts are the ones the game itself iterates for {@code asUnformattedString}. A
     * name split across parts stays. The same text if the name is not a valid account name or nothing matched.
     */
    public static Text replaceName(Text msg, String name, String with) {
        if (msg == null || !ChatText.validName(name) || with == null) {
            return msg;
        }
        String all = msg.asUnformattedString();
        if (ChatText.replaceName(all, name, with) == all) {
            return msg;
        }
        Text out = new LiteralText("");
        for (Text part : msg) {
            out.append(new LiteralText(ChatText.replaceName(part.computeValue(), name, with))
                    .setStyle(part.getStyle().deepCopy()));
        }
        return out;
    }

    /** The tab list name of an entry: the nick for the own entry while 47 shows it there. Cached by reference. */
    public static String tabName(HengstCore core, String shown, boolean own, String ownName) {
        if (!own || !HengstLegacyMod.ENABLED || !FeatureState.on(NickHiderTweak.NUMBER)) {
            return shown;
        }
        return core.nickHider().tab(shown, ownName);
    }

    /** The nametag text of an entity: the nick for the own player while 47 shows it there. Cached by reference. */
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
