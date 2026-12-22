package io.github.clemensjl.hengst.mod.modern;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.mojang.blaze3d.platform.InputConstants;
import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.chat.AutoGgTriggers;
import io.github.clemensjl.hengst.mod.common.chat.ChatText;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import io.github.clemensjl.hengst.mod.common.platform.InputView;
import io.github.clemensjl.hengst.mod.common.platform.Platform;
import io.github.clemensjl.hengst.mod.common.platform.TimeSource;
import io.github.clemensjl.hengst.mod.common.platform.UiKey;
import io.github.clemensjl.hengst.mod.common.platform.UiScreen;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import net.minecraft.ChatFormatting;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.Style;
import net.minecraft.network.chat.TextColor;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** M6 on 1.21.11 and 26.3: the adapter side of chat (42), auto text (46), nametags (35) and the nick hider (47). */
class ModernChatTest {
    static final String TRIGGERS = "{\"schema\":1,\"servers\":[{\"hosts\":[\"example.net\"],"
            + "\"triggers\":[\"1st Killer - \"]}]}";

    @TempDir Path dir;
    final List<String> sent = new ArrayList<String>();
    String server;
    HengstCore core;

    @BeforeEach void setUp() {
        HengstModernMod.ENABLED = true;
        core = HengstCore.start(platform(), TimeSource.SYSTEM);
    }

    @AfterEach void tearDown() {
        for (String id : new String[] {"chat", "auto_text", "nametags", "nick_hider"}) {
            core.activeProfile().module(id).setEnabled(false);
        }
        core.applyConfigForTest();
        HengstModernMod.ENABLED = false;
    }

    void enable(String id) {
        core.activeProfile().module(id).setEnabled(true);
        core.applyConfigForTest();
    }

    Platform platform() {
        GameView view = new GameView() {
            @Override public boolean inWorld() { return true; }
            @Override public double playerX() { return 0; }
            @Override public double playerY() { return 0; }
            @Override public double playerZ() { return 0; }
            @Override public float playerYaw() { return 0; }
            @Override public boolean hudHidden() { return false; }
            @Override public boolean debugOverlayOpen() { return false; }
            @Override public boolean screenOpen() { return false; }
            @Override public String serverAddress() { return server; }
            @Override public int pingMillis() { return -1; }
            @Override public Object worldIdentity() { return null; }
            @Override public boolean reducedDebugInfo() { return false; }
        };
        return new Platform() {
            @Override public GameVersion version() { return ModernPlatform.gameVersion(); }
            @Override public GameView game() { return view; }
            @Override public InputView input() { return null; }
            @Override public Path configDir() { return dir; }
            @Override public String languageCode() { return "en_us"; }
            @Override public void logWarning(String message) { }
            @Override public void openScreen(UiScreen screen) { }
            @Override public void closeScreen() { }
            @Override public boolean sendChat(String message) { return sent.add(message); }
        };
    }

    // ---- input ----

    @Test void home_and_end_reach_the_text_fields() {
        assertEquals(UiKey.HOME, ModernInput.uiKey(InputConstants.KEY_HOME));
        assertEquals(UiKey.END, ModernInput.uiKey(InputConstants.KEY_END));
    }

    @Test void typed_characters_are_printable_bmp_only() {
        assertEquals('a', ModernInput.typedChar('a'));
        assertEquals('\u00e4', ModernInput.typedChar(0xE4));
        assertEquals(0, ModernInput.typedChar(0x0A));
        assertEquals(0, ModernInput.typedChar(0x7F));
        assertEquals(0, ModernInput.typedChar(0x1F600), "outside the BMP");
        assertEquals(0, ModernInput.typedChar(0xD83D), "a lone surrogate");
        assertEquals(0, ModernInput.typedChar(-1));
    }

    // ---- 42 chat ----

    @Test void the_history_is_the_games_while_the_chat_tweak_is_off() {
        assertEquals(100, ModernChat.history(core, 100));
        enable("chat");
        assertEquals(300, ModernChat.history(core, 100));
        HengstModernMod.ENABLED = false;
        assertEquals(100, ModernChat.history(core, 100), "a switched-off mod changes nothing");
    }

    @Test void a_line_is_left_alone_while_chat_and_nick_hider_are_off() {
        Component msg = Component.literal("<Steve> hi");
        assertSame(msg, ModernChat.decorate(core, null, msg, "Steve"));
    }

    @Test void time_stamp_and_stack_count_frame_the_line_and_keep_its_style() {
        core.activeProfile().module("chat").setOption("timestamps", true);
        enable("chat");
        Component msg = Component.literal("hello").withStyle(ChatFormatting.RED);
        Component first = ModernChat.decorate(core, null, msg, "Steve");
        assertTrue(first.getString().matches("\\[\\d\\d:\\d\\d\\] hello"), first.getString());
        Component second = ModernChat.decorate(core, null, msg, "Steve");
        assertTrue(second.getString().matches("\\[\\d\\d:\\d\\d\\] hello \\(x2\\)"), second.getString());
        boolean red = false;
        for (Component part : second.toFlatList(Style.EMPTY)) {
            if (part.getString().equals("hello")) red = TextColor.fromLegacyFormat(ChatFormatting.RED).equals(part.getStyle().getColor());
        }
        assertTrue(red, "the line keeps its own style");
    }

    @Test void the_search_hides_lines_without_the_query_and_is_literal() {
        enable("chat");
        assertTrue(ModernChat.shown(core, Component.literal("anything")), "no query");
        core.chatTweak().setQuery("fox");
        assertTrue(ModernChat.shown(core, Component.literal("the \u00a7cFox jumps")));
        assertFalse(ModernChat.shown(core, Component.literal("the dog")));
        core.chatTweak().setQuery(".*");
        assertFalse(ModernChat.shown(core, Component.literal("the dog")));
    }

    // ---- 46 auto text ----

    @Test void system_lines_drive_autogg_and_overlay_lines_do_not() {
        core.autoText().setTriggers(AutoGgTriggers.parse(TRIGGERS, w -> { }));
        core.activeProfile().module("auto_text").setOption("autogg", true);
        enable("auto_text");
        server = "mc.example.net";
        core.onClientTick();
        ModernChat.onGameMessage(core, Component.literal("1st Killer - Alex"), true);
        assertTrue(sent.isEmpty(), "action bar line");
        ModernChat.onGameMessage(core, Component.literal("1st Killer - Alex"), false);
        assertEquals(Arrays.asList("gg"), sent);
    }

    @Test void sending_needs_a_connection() {
        assertFalse(new ModernPlatform().sendChat("hello"), "no game, no connection");
        assertFalse(new ModernPlatform().sendChat("/kill"), "never a command");
    }

    // ---- 47 nick hider and 35 nametags ----

    @Test void the_own_name_is_replaced_per_segment_keeping_styles() {
        Component msg = Component.literal("<").append(Component.literal("Steve").withStyle(ChatFormatting.GOLD))
                .append(Component.literal("> hi Steve"));
        Component out = ModernChat.replaceName(msg, "Steve", "You");
        assertEquals("<You> hi You", out.getString());
        boolean gold = false;
        for (Component part : out.toFlatList(Style.EMPTY)) {
            if (part.getString().equals("You") && part.getStyle().getColor() != null) {
                gold = TextColor.fromLegacyFormat(ChatFormatting.GOLD).equals(part.getStyle().getColor());
            }
        }
        assertTrue(gold);
        Component none = Component.literal("<Alex> hi");
        assertSame(none, ModernChat.replaceName(none, "Steve", "You"));
        assertSame(none, ModernChat.replaceName(none, "a.b", "You"));
    }

    @Test void the_nick_reaches_chat_tab_and_nametag_only_for_the_own_name() {
        core.activeProfile().module("nick_hider").setOption("nick", "Ghost");
        enable("nick_hider");
        assertEquals("<Ghost> hi", ModernChat.decorate(core, null, Component.literal("<Steve> hi"), "Steve").getString());
        Component tab = Component.literal("Steve");
        assertEquals("Ghost", ModernChat.tabName(core, tab, true, "Steve").getString());
        assertSame(ModernChat.tabName(core, tab, true, "Steve"), ModernChat.tabName(core, tab, true, "Steve"),
                "cached: a frame that asks again builds nothing");
        assertSame(tab, ModernChat.tabName(core, tab, false, "Steve"), "another player's entry");
        assertEquals("Ghost", ModernChat.nametag(core, Component.literal("Steve"), true, "Steve").getString());
        Component other = Component.literal("Steve");
        assertSame(other, ModernChat.nametag(core, other, false, "Steve"));
    }

    /** The tab name as PlayerTabOverlay.getNameForDisplay builds it for a team with a prefix: new in every call. */
    static Component gameTabName(String name) {
        return Component.empty().append(Component.literal("[VIP] ").withStyle(ChatFormatting.GOLD))
                .append(Component.literal(name)).withStyle(ChatFormatting.GOLD);
    }

    /** The nametag as Player.getDisplayName builds it (click, hover, insertion): new in every call. */
    static Component gameNametag(String name) {
        return Component.literal(name).withStyle(s -> s
                .withClickEvent(new net.minecraft.network.chat.ClickEvent.SuggestCommand("/tell " + name + " "))
                .withHoverEvent(new net.minecraft.network.chat.HoverEvent.ShowText(Component.literal(name)))
                .withInsertion("00000000-0000-0000-0000-000000000001"));
    }

    /**
     * The game builds the tab name and the nametag anew in every frame (an equal component, a new object). With the
     * nick hider on, answering such a frame allocates nothing more once the name was replaced: the cache compares by
     * content, not by reference.
     */
    @Test void a_name_the_game_builds_anew_each_frame_allocates_nothing() {
        core.activeProfile().module("nick_hider").setOption("nick", "Ghost");
        enable("nick_hider");
        Component[] tabs = new Component[16];
        Component[] tags = new Component[16];
        for (int i = 0; i < tabs.length; i++) {
            tabs[i] = gameTabName("Steve");
            tags[i] = gameNametag("Steve");
        }
        for (int i = 0; i < 2000; i++) {
            ModernChat.tabName(core, tabs[i & 15], true, "Steve");
            ModernChat.nametag(core, tags[i & 15], true, "Steve");
        }
        com.sun.management.ThreadMXBean mx =
                (com.sun.management.ThreadMXBean) java.lang.management.ManagementFactory.getThreadMXBean();
        long before = mx.getCurrentThreadAllocatedBytes();
        for (int i = 0; i < 2000; i++) {
            ModernChat.tabName(core, tabs[i & 15], true, "Steve");
            ModernChat.nametag(core, tags[i & 15], true, "Steve");
        }
        long allocated = mx.getCurrentThreadAllocatedBytes() - before;
        // The JIT adds a one-off of a few KB; one allocation per frame would be over 30 KB.
        assertTrue(allocated < 8192, "allocated " + allocated + " bytes in 2000 frames (tab and nametag)");
        assertEquals("[VIP] Ghost", ModernChat.tabName(core, tabs[3], true, "Steve").getString());
        Component tag = ModernChat.nametag(core, tags[5], true, "Steve");
        assertEquals("Ghost", tag.getString());
        boolean kept = false;
        for (Component part : tag.toFlatList(Style.EMPTY)) {
            kept |= part.getString().equals("Ghost") && part.getStyle().getClickEvent() != null;
        }
        assertTrue(kept, "the cached nametag keeps the game's style");
    }

    @Test void a_changed_name_is_never_answered_from_the_cache() {
        core.activeProfile().module("nick_hider").setOption("nick", "Ghost");
        enable("nick_hider");
        assertEquals("[VIP] Ghost", ModernChat.tabName(core, gameTabName("Steve"), true, "Steve").getString());
        Component mvp = Component.literal("[MVP] ").append(Component.literal("Steve"));
        assertEquals("[MVP] Ghost", ModernChat.tabName(core, mvp, true, "Steve").getString(), "the server changed it");
        Component red = Component.literal("Steve").withStyle(ChatFormatting.RED);
        Component redOut = ModernChat.tabName(core, red, true, "Steve");
        assertEquals(TextColor.fromLegacyFormat(ChatFormatting.RED),
                redOut.toFlatList(Style.EMPTY).get(0).getStyle().getColor(), "only the style changed");
        assertEquals("Steve", ModernChat.tabName(core, Component.literal("Steve"), true, "Alex").getString(),
                "another account");
        core.activeProfile().module("nick_hider").setOption("nick", "Shade");
        core.applyConfigForTest();
        assertEquals("[VIP] Shade", ModernChat.tabName(core, gameTabName("Steve"), true, "Steve").getString(),
                "a new nick");
        assertEquals("Shade", ModernChat.nametag(core, gameNametag("Steve"), true, "Steve").getString());
    }

    @Test void the_own_nametag_shows_in_third_person_only() {
        assertFalse(ModernChat.showOwnName(core, false, true, false, false, false), "tweak off");
        enable("nametags");
        assertTrue(ModernChat.showOwnName(core, false, true, false, false, false));
        assertFalse(ModernChat.showOwnName(core, false, true, true, false, false), "first person");
        assertFalse(ModernChat.showOwnName(core, false, true, false, true, false), "invisible");
        assertFalse(ModernChat.showOwnName(core, false, true, false, false, true), "HUD hidden");
        assertFalse(ModernChat.showOwnName(core, false, false, false, false, false), "not the own camera entity");
        assertTrue(ModernChat.showOwnName(core, true, false, false, false, false), "the game's own yes stays");
    }

    // ---- M6 security review ----

    /** The chat as the mixin offers it: counts rebuilds, keeps the newest stored line. */
    static final class FakeChat implements ModernChat.ChatAccess {
        int refreshes;
        int drops;
        Component newest;

        @Override public void hengst$refresh() { refreshes++; }

        @Override public boolean hengst$dropNewest(Component line) {
            if (line == null || line != newest) return false;
            drops++;
            return true;
        }
    }

    static String repeat(char c, int n) {
        StringBuilder sb = new StringBuilder(n);
        for (int i = 0; i < n; i++) sb.append(c);
        return sb.toString();
    }

    @Test void a_stacked_repeat_replaces_only_the_newest_line_and_rebuilds_nothing() {
        enable("chat");
        FakeChat chat = new FakeChat();
        Component msg = Component.literal(repeat('w', 20_000));
        for (int i = 0; i < 1000; i++) {
            chat.newest = ModernChat.decorate(core, chat, msg, "Steve");
        }
        assertEquals(0, chat.refreshes, "no rebuild of the whole history per stacked line");
        assertEquals(999, chat.drops);
        assertTrue(chat.newest.getString().endsWith(" (x1000)"), "the count still runs");
    }

    @Test void typing_in_the_search_bar_rebuilds_at_most_once_per_tick() {
        enable("chat");
        FakeChat chat = new FakeChat();
        for (String q : new String[] {"f", "fo", "fox", "foxe", "foxes"}) ModernChat.onQuery(core, q);
        assertEquals(0, chat.refreshes, "no rebuild per keystroke");
        ModernChat.tick(core, chat);
        assertEquals(1, chat.refreshes);
        ModernChat.tick(core, chat);
        assertEquals(1, chat.refreshes, "nothing changed since");
        assertFalse(ModernChat.shown(core, Component.literal("the dog")), "the filter already uses the new query");
    }

    @Test void a_reopened_or_resized_search_bar_shows_the_active_query() {
        enable("chat");
        assertEquals("", ModernChat.searchText(core));
        ModernChat.onQuery(core, "Fox");
        assertEquals("fox", ModernChat.searchText(core), "field and filter stay in step");
        ModernChat.onQuery(core, "");
        assertEquals("", ModernChat.searchText(core));
    }

    @Test void long_lines_are_read_only_up_to_the_line_limit() {
        Component big = Component.literal(repeat('a', 50_000)).append(Component.literal(repeat('b', 50_000)));
        assertEquals(ChatText.MAX_LINE, ModernChat.plainOf(big).length());
        assertEquals("ab", ModernChat.plainOf(Component.literal("a§cb")));
    }

    @Test void the_own_name_is_replaced_across_segments_and_in_any_case() {
        ChatFormatting[] colors = {ChatFormatting.RED, ChatFormatting.GOLD, ChatFormatting.YELLOW,
            ChatFormatting.GREEN, ChatFormatting.AQUA};
        String name = "sTeVe";
        Component msg = Component.literal("<");
        for (int i = 0; i < 5; i++) {
            ((net.minecraft.network.chat.MutableComponent) msg).append(
                    Component.literal(name.substring(i, i + 1)).withStyle(colors[i]));
        }
        ((net.minecraft.network.chat.MutableComponent) msg).append(Component.literal("> hi STEVE"));
        Component out = ModernChat.replaceName(msg, "Steve", "You");
        assertEquals("<You> hi You", out.getString());
        boolean red = false;
        for (Component part : out.toFlatList(Style.EMPTY)) {
            if (part.getString().equals("You") && part.getStyle().getColor() != null) {
                red = TextColor.fromLegacyFormat(ChatFormatting.RED).equals(part.getStyle().getColor());
            }
        }
        assertTrue(red, "the nick takes the first letter's style");
    }

    @Test void a_failing_chat_hook_keeps_the_games_behaviour() {
        enable("chat");
        core.chatTweak().setQuery("fox");
        // No core is installed in unit tests: every guarded hook fails inside and must answer as the game does.
        assertTrue(ModernChat.onShown(Component.literal("the dog")), "a failure hides nothing");
        assertEquals(100, ModernChat.onHistory(100), "a failure keeps the game's length");
        org.junit.jupiter.api.Assertions.assertDoesNotThrow(() -> ModernChat.onCleared());
        assertTrue(HengstModernMod.ENABLED, "a runtime failure does not switch the mod off");
    }
}
