package io.github.clemensjl.hengst.mod.modern;

import com.mojang.blaze3d.platform.InputConstants;
import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.chat.AutoTextFeature;
import io.github.clemensjl.hengst.mod.common.chat.ChatText;
import io.github.clemensjl.hengst.mod.common.chat.ChatTweak;
import io.github.clemensjl.hengst.mod.common.chat.NametagTweak;
import io.github.clemensjl.hengst.mod.common.chat.NickHiderTweak;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import java.util.Optional;
import java.util.UUID;
import net.fabricmc.fabric.api.client.message.v1.ClientReceiveMessageEvents;
import net.fabricmc.fabric.api.client.screen.v1.ScreenEvents;
import net.fabricmc.fabric.api.client.screen.v1.ScreenKeyboardEvents;
import net.fabricmc.fabric.api.client.screen.v1.Screens;
import net.minecraft.ChatFormatting;
import net.minecraft.client.Minecraft;
import net.minecraft.client.User;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.ChatScreen;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.MutableComponent;
import net.minecraft.network.chat.Style;
import net.minecraft.world.entity.Entity;
import net.minecraft.world.entity.LivingEntity;

/**
 * M6 on 1.21.11 and 26.3: chat (42), auto text (46), own nametag (35) and nick hider (47). The mixins
 * ({@code ChatComponentMixin}, {@code EntityRendererMixin}, {@code LivingEntityRendererMixin},
 * {@code PlayerTabOverlayNamesMixin}) check {@link HengstModernMod#ENABLED} and the feature bit first and call in here.
 *
 * <p>Foreign text (chat lines, names from the server) is only read: its plain form goes to literal compares in the
 * core ({@link ChatText}), and its styled segments are copied with the own name replaced. Nothing of it is stored
 * beyond the last decorated line (an identity for stacking), used as a pattern, path, command or format string, or
 * sent. The only thing sent is the player's own option text through {@link ModernPlatform#sendChat}, decided by the
 * core.
 *
 * <p>Client thread only.
 */
public final class ModernChat {
    private static final int SEARCH_WIDTH = 150;
    private static final int SEARCH_HEIGHT = 12;

    /** The chat mixin's own methods, through the interface the mixin implements. */
    public interface ChatAccess {
        /** Rebuilds the shown lines from the stored ones (the game's refreshTrimmedMessages). */
        void hengst$refresh();

        /**
         * Removes the newest stored line if it is exactly {@code line}, and its wrapped lines from the shown ones if
         * they are the newest shown (no rebuild of the rest); true if the stored line was removed.
         */
        boolean hengst$dropNewest(Component line);
    }

    // The last line this class decorated: the stored line a stacked repeat replaces. Compared by identity only.
    private static Component lastLine;
    private static final Memo TAB = new Memo();
    private static final Memo TAG = new Memo();

    private ModernChat() {}

    /** Listeners: system lines for AutoGG, and the search bar on the chat screen. */
    static void register() {
        ClientReceiveMessageEvents.GAME.register((message, overlay) -> {
            if (HengstModernMod.ENABLED) {
                onGameMessage(HengstModernMod.core(), message, overlay);
            }
        });
        ScreenEvents.AFTER_INIT.register((client, screen, width, height) -> {
            if (HengstModernMod.ENABLED && screen instanceof ChatScreen) {
                try {
                    addSearchBar(HengstModernMod.core(), client, screen, width, height);
                } catch (RuntimeException | LinkageError e) {
                    HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
                }
            }
        });
    }

    /** The chat: on the HUD in 26.x, on Gui in 1.21.11. */
    public static ChatComponent chatOf(Minecraft mc) {
        //? if >=26.1 {
        return mc.gui.hud.getChat();
        //?} else {
        /*return mc.gui.getChat();
        *///?}
    }

    /** The own account name (the session's, not the server's display name). */
    public static String ownName() {
        return Minecraft.getInstance().getUser().getName();
    }

    // ---- 42 chat ----

    /** The game's history length (its constant 100) or the tweak's. */
    public static int history(HengstCore core, int game) {
        if (!HengstModernMod.ENABLED || !FeatureState.on(ChatTweak.NUMBER)) {
            return game;
        }
        return core.chatTweak().history(game);
    }

    /**
     * A new chat line as the chat stores it: the own name replaced (47), then time stamp and stack count (42). A
     * repeat of the line before replaces it: the previous stored line and its shown lines are removed, nothing else is
     * rebuilt. The same component while both tweaks are off. {@code chat} may be null.
     */
    public static Component decorate(HengstCore core, ChatAccess chat, Component msg, String ownName) {
        if (!HengstModernMod.ENABLED || msg == null) {
            return msg;
        }
        Component out = msg;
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
        MutableComponent line = Component.empty();
        if (!prefix.isEmpty()) {
            line.append(Component.literal(prefix).withStyle(ChatFormatting.GRAY));
        }
        line.append(out);
        if (count > 1) {
            line.append(Component.literal(ChatTweak.countSuffix(count)).withStyle(ChatFormatting.GRAY));
        }
        lastLine = line;
        return line;
    }

    /** From the chat mixin: {@link #decorate} for the running game, fenced; a failure keeps the line as it came. */
    public static Component onAddMessage(ChatAccess chat, Component msg) {
        try {
            return decorate(HengstModernMod.core(), chat, msg, ownName());
        } catch (RuntimeException | LinkageError e) {
            HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
            return msg;
        }
    }

    /** The chat was cleared: the next line starts a new count. */
    public static void onClear(HengstCore core) {
        lastLine = null;
        core.chatTweak().resetStack();
    }

    /** Whether a stored line is shown under the current search query; true while the tweak is off. */
    public static boolean shown(HengstCore core, Component line) {
        if (!HengstModernMod.ENABLED || !FeatureState.on(ChatTweak.NUMBER)) {
            return true;
        }
        ChatTweak tweak = core.chatTweak();
        return tweak.query().isEmpty() || tweak.shown(plainOf(line));
    }

    // ---- from the chat mixin (which checks ENABLED and the feature bit first); fenced, a failure acts as the game ----

    /** {@link #history} for the running game; a failure keeps the game's length. */
    public static int onHistory(int game) {
        try {
            return history(HengstModernMod.core(), game);
        } catch (RuntimeException | LinkageError e) {
            HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
            return game;
        }
    }

    /** {@link #shown} for the running game; a failure shows the line. */
    public static boolean onShown(Component line) {
        try {
            return shown(HengstModernMod.core(), line);
        } catch (RuntimeException | LinkageError e) {
            HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
            return true;
        }
    }

    /** {@link #onClear} for the running game; a failure changes nothing. */
    public static void onCleared() {
        try {
            onClear(HengstModernMod.core());
        } catch (RuntimeException | LinkageError e) {
            HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
        }
    }

    /**
     * The plain text of a line, read only up to {@link ChatText#MAX_LINE} characters (the visit stops there), without
     * formatting codes and control characters. What the chat tweak compares and searches.
     */
    public static String plainOf(Component line) {
        if (line == null) {
            return "";
        }
        StringBuilder sb = new StringBuilder();
        line.visit(text -> {
            int room = ChatText.MAX_LINE - sb.length();
            if (text.length() >= room) {
                sb.append(text, 0, room);
                return Optional.of(Boolean.TRUE);
            }
            sb.append(text);
            return Optional.empty();
        });
        return ChatText.plain(sb.toString());
    }

    /** Once per client tick: rebuilds the shown lines if the query changed since (at most once per tick). */
    public static void tick(HengstCore core, ChatAccess chat) {
        if (core.chatTweak().takeRefresh() && chat != null) {
            chat.hengst$refresh();
        }
    }

    /** {@link #tick} for the running game, from the client tick (which is fenced). */
    static void onTick(HengstCore core, Minecraft client) {
        ChatComponent chat = client == null || client.gui == null ? null : chatOf(client);
        tick(core, chat instanceof ChatAccess ? (ChatAccess) chat : null);
    }

    /** The text a new search bar starts with: the active query, so field and filter agree after a rebuild. */
    public static String searchText(HengstCore core) {
        return core.chatTweak().query();
    }

    /**
     * The search bar above the chat lines of an open chat screen: typing filters the shown lines (literal,
     * case-insensitive, at most {@link ChatTweak#MAX_QUERY} characters); Enter in it sends nothing; closing the chat
     * clears the query. Never stored.
     */
    static void addSearchBar(HengstCore core, Minecraft client, Screen screen, int width, int height) {
        if (!FeatureState.on(ChatTweak.NUMBER) || !core.chatTweak().searchBar()) {
            return;
        }
        ChatComponent chat = chatOf(client);
        double scale = client.options.chatScale().get();
        double lineHeight = 9.0 * (client.options.chatLineSpacing().get() + 1.0);
        int chatTop = height - 40 - (int) Math.ceil(chat.getLinesPerPage() * lineHeight * scale);
        int y = Math.max(2, chatTop - SEARCH_HEIGHT - 2);
        int w = Math.max(20, Math.min(SEARCH_WIDTH, width - 4));
        String hint = core.text("hengst.chat.search");
        EditBox box = new EditBox(client.font, 2, y, w, SEARCH_HEIGHT, Component.literal(hint));
        box.setMaxLength(ChatTweak.MAX_QUERY);
        box.setHint(Component.literal(hint).withStyle(ChatFormatting.DARK_GRAY));
        // A rebuilt screen (window resized) gets a new field: it shows the query that still filters.
        box.setValue(searchText(core));
        box.setResponder(text -> onQuery(core, text));
        //? if >=26.1 {
        Screens.getWidgets(screen).add(box);
        //?} else {
        /*Screens.getButtons(screen).add(box);
        *///?}
        ScreenKeyboardEvents.allowKeyPress(screen).register((s, key) -> !(box.isFocused() && isEnter(key.key())));
        ScreenEvents.remove(screen).register(s -> onQuery(core, ""));
    }

    static boolean isEnter(int key) {
        return key == InputConstants.KEY_RETURN || key == InputConstants.KEY_NUMPADENTER;
    }

    /** The search bar's text changed: sets the query; the shown lines are rebuilt in the next tick ({@link #tick}). */
    static void onQuery(HengstCore core, String text) {
        if (!HengstModernMod.ENABLED) {
            return;
        }
        try {
            core.chatTweak().setQuery(text);
        } catch (RuntimeException | LinkageError e) {
            HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
        }
    }

    // ---- 46 auto text ----

    /** A line from the server (Fabric's GAME event): system lines only, never action bar text, go to AutoGG. */
    public static void onGameMessage(HengstCore core, Component message, boolean overlay) {
        if (overlay || message == null || !FeatureState.on(AutoTextFeature.NUMBER)) {
            return;
        }
        core.onServerChat(plainOf(message));
    }

    // ---- 47 nick hider, 35 nametags ----

    /**
     * The component with every whole occurrence of {@code name} replaced ({@link ChatText#replaceNameAcross}: any
     * case, also split across segments as in a gradient name, also through formatting codes), each segment keeping its
     * style (colour, click and hover); the nick takes the style of the name's first letter. The same component if the
     * name is not a valid account name or nothing matched. Linear in the line's length.
     */
    public static Component replaceName(Component msg, String name, String with) {
        if (msg == null || !ChatText.validName(name) || with == null) {
            return msg;
        }
        java.util.List<String> texts = new java.util.ArrayList<String>();
        java.util.List<Style> styles = new java.util.ArrayList<Style>();
        msg.visit((style, text) -> {
            texts.add(text);
            styles.add(style);
            return Optional.empty();
        }, Style.EMPTY);
        String[] parts = ChatText.replaceNameAcross(texts.toArray(new String[0]), name, with);
        if (parts == null) {
            return msg;
        }
        MutableComponent out = Component.empty();
        for (int i = 0; i < parts.length; i++) {
            if (!parts[i].isEmpty()) {
                out.append(Component.literal(parts[i]).setStyle(styles.get(i)));
            }
        }
        return out;
    }

    /** The tab list name of an entry: the nick for the own entry while 47 shows it there. Cached by reference. */
    public static Component tabName(HengstCore core, Component shown, boolean own, String ownName) {
        if (!own || !HengstModernMod.ENABLED || !FeatureState.on(NickHiderTweak.NUMBER)
                || !core.nickHider().inTab()) {
            return shown;
        }
        return TAB.get(shown, ownName, core.nickHider().nick());
    }

    /** The nametag text of an entity: the nick for the own player while 47 shows it there. Cached by reference. */
    public static Component nametag(HengstCore core, Component shown, boolean own, String ownName) {
        if (!own || !HengstModernMod.ENABLED || !FeatureState.on(NickHiderTweak.NUMBER)
                || !core.nickHider().inNametag()) {
            return shown;
        }
        return TAG.get(shown, ownName, core.nickHider().nick());
    }

    /**
     * Whether a nametag is drawn: the game's answer, or for the own player while 35 is on, yes in third person when
     * the player is the camera entity, not invisible and the HUD is shown.
     */
    public static boolean showOwnName(HengstCore core, boolean vanilla, boolean cameraEntity, boolean firstPerson,
            boolean invisible, boolean hudHidden) {
        if (vanilla) {
            return true;
        }
        if (!HengstModernMod.ENABLED || !FeatureState.on(NametagTweak.NUMBER) || !core.nametagTweak().showOwn()) {
            return false;
        }
        return cameraEntity && !firstPerson && !invisible && !hudHidden;
    }

    // ---- from the name mixins (each checks ENABLED and the feature bit first); fenced, a failure changes nothing ----

    /** LivingEntityRenderer.shouldShowName returned false: true to draw the own nametag anyway (35). */
    public static boolean onShouldShowName(LivingEntity entity) {
        try {
            Minecraft mc = Minecraft.getInstance();
            if (entity == null || entity != mc.player) {
                return false;
            }
            //? if >=26.1 {
            boolean hudHidden = mc.gui.hud.isHidden();
            //?} else {
            /*boolean hudHidden = mc.options.hideGui;
            *///?}
            return showOwnName(HengstModernMod.core(), false, mc.getCameraEntity() == entity,
                    mc.options.getCameraType().isFirstPerson(), entity.isInvisible(), hudHidden);
        } catch (RuntimeException | LinkageError e) {
            HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
            return false;
        }
    }

    /** EntityRenderer.getNameTag: the nick on the own player's nametag (47). */
    public static Component onNameTag(Entity entity, Component shown) {
        try {
            Minecraft mc = Minecraft.getInstance();
            boolean own = entity != null && entity == mc.player;
            return own ? nametag(HengstModernMod.core(), shown, true, ownName()) : shown;
        } catch (RuntimeException | LinkageError e) {
            HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
            return shown;
        }
    }

    /** PlayerTabOverlay.getNameForDisplay: the nick on the own entry (47), matched by the account's UUID. */
    public static Component onTabName(PlayerInfo info, Component shown) {
        try {
            User user = Minecraft.getInstance().getUser();
            UUID id = info == null ? null : info.getProfile().id();
            boolean own = id != null && id.equals(user.getProfileId());
            return own ? tabName(HengstModernMod.core(), shown, true, user.getName()) : shown;
        } catch (RuntimeException | LinkageError e) {
            HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
            return shown;
        }
    }

    /** One remembered replacement: the same input, name and nick give the same output object. */
    private static final class Memo {
        private Component in;
        private String name;
        private String nick;
        private Component out;

        Component get(Component shown, String ownName, String nickName) {
            if (shown != in || ownName != name || nickName != nick || out == null) {
                in = shown;
                name = ownName;
                nick = nickName;
                out = replaceName(shown, ownName, nickName);
            }
            return out;
        }
    }
}
