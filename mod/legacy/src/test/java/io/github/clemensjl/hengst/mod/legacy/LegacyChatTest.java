package io.github.clemensjl.hengst.mod.legacy;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.chat.AutoGgTriggers;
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
import net.minecraft.text.LiteralText;
import net.minecraft.text.Style;
import net.minecraft.text.Text;
import net.minecraft.util.Formatting;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;
import org.lwjgl.input.Keyboard;

/** M6 on 1.8.9: the adapter side of chat (42), auto text (46), nametags (35) and the nick hider (47). */
class LegacyChatTest {
    static final String TRIGGERS = "{\"schema\":1,\"servers\":[{\"hosts\":[\"example.net\"],"
            + "\"triggers\":[\"1st Killer - \"]}]}";

    @TempDir Path dir;
    final List<String> sent = new ArrayList<String>();
    String server;
    HengstCore core;

    @BeforeEach void setUp() {
        HengstLegacyMod.ENABLED = true;
        core = HengstCore.start(platform(), TimeSource.SYSTEM);
    }

    @AfterEach void tearDown() {
        for (String id : new String[] {"chat", "auto_text", "nametags", "nick_hider"}) {
            core.activeProfile().module(id).setEnabled(false);
        }
        core.applyConfigForTest();
        HengstLegacyMod.ENABLED = false;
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
            @Override public GameVersion version() { return GameVersion.V1_8_9; }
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
        assertEquals(UiKey.HOME, LegacyInput.uiKey(Keyboard.KEY_HOME));
        assertEquals(UiKey.END, LegacyInput.uiKey(Keyboard.KEY_END));
    }

    @Test void typed_characters_are_printable_only() {
        assertEquals('a', LegacyInput.typedChar('a'));
        assertEquals('\u00e4', LegacyInput.typedChar('\u00e4'));
        assertEquals(0, LegacyInput.typedChar('\b'));
        assertEquals(0, LegacyInput.typedChar('\r'));
        assertEquals(0, LegacyInput.typedChar((char) 0x7F));
        assertEquals(0, LegacyInput.typedChar('\ud83d'), "a lone surrogate");
        assertEquals(0, LegacyInput.typedChar((char) 0), "a key without a character");
    }

    // ---- 42 chat ----

    @Test void the_history_is_the_games_while_the_chat_tweak_is_off() {
        assertEquals(100, LegacyChat.history(core, 100));
        enable("chat");
        assertEquals(300, LegacyChat.history(core, 100));
        HengstLegacyMod.ENABLED = false;
        assertEquals(100, LegacyChat.history(core, 100), "a switched-off mod changes nothing");
    }

    @Test void a_line_is_left_alone_while_chat_and_nick_hider_are_off() {
        Text msg = new LiteralText("<Steve> hi");
        assertSame(msg, LegacyChat.decorate(core, null, msg, "Steve"));
    }

    @Test void time_stamp_and_stack_count_frame_the_line_and_keep_its_style() {
        core.activeProfile().module("chat").setOption("timestamps", true);
        enable("chat");
        Text msg = new LiteralText("hello").setStyle(new Style().setFormatting(Formatting.RED));
        Text first = LegacyChat.decorate(core, null, msg, "Steve");
        assertTrue(first.asUnformattedString().matches("\\[\\d\\d:\\d\\d\\] hello"), first.asUnformattedString());
        Text second = LegacyChat.decorate(core, null, msg, "Steve");
        assertTrue(second.asUnformattedString().matches("\\[\\d\\d:\\d\\d\\] hello \\(x2\\)"),
                second.asUnformattedString());
        boolean red = false;
        for (Text part : second) {
            if (part.computeValue().equals("hello")) red = part.getStyle().getColor() == Formatting.RED;
        }
        assertTrue(red, "the line keeps its own style");
    }

    @Test void the_search_hides_lines_without_the_query_and_is_literal() {
        enable("chat");
        assertTrue(LegacyChat.shown(core, new LiteralText("anything")), "no query");
        core.chatTweak().setQuery("fox");
        assertTrue(LegacyChat.shown(core, new LiteralText("the \u00a7cFox jumps")));
        assertFalse(LegacyChat.shown(core, new LiteralText("the dog")));
        core.chatTweak().setQuery(".*");
        assertFalse(LegacyChat.shown(core, new LiteralText("the dog")));
    }

    // ---- 46 auto text ----

    @Test void server_lines_drive_autogg() {
        core.autoText().setTriggers(AutoGgTriggers.parse(TRIGGERS, w -> { }));
        core.activeProfile().module("auto_text").setOption("autogg", true);
        enable("auto_text");
        server = "mc.example.net";
        core.onClientTick();
        LegacyChat.onServerLine(core, new LiteralText("<Alex> 1st Killer - Alex"));
        assertTrue(sent.isEmpty(), "a player's line");
        LegacyChat.onServerLine(core, new LiteralText("1st Killer - ").append(new LiteralText("Alex")));
        assertEquals(Arrays.asList("gg"), sent);
    }

    @Test void sending_needs_a_player_and_never_sends_a_command() {
        assertFalse(new LegacyPlatform().sendChat("hello"), "no game, no player");
        assertFalse(new LegacyPlatform().sendChat("/kill"));
    }

    // ---- 47 nick hider and 35 nametags ----

    @Test void the_own_name_is_replaced_per_part_keeping_styles() {
        Text msg = new LiteralText("<").append(new LiteralText("Steve").setStyle(new Style().setFormatting(Formatting.GOLD)))
                .append(new LiteralText("> hi Steve"));
        Text out = LegacyChat.replaceName(msg, "Steve", "You");
        assertEquals("<You> hi You", out.asUnformattedString());
        boolean gold = false;
        for (Text part : out) {
            if (part.computeValue().equals("You") && part.getStyle().getColor() == Formatting.GOLD) gold = true;
        }
        assertTrue(gold);
        Text none = new LiteralText("<Alex> hi");
        assertSame(none, LegacyChat.replaceName(none, "Steve", "You"));
        assertSame(none, LegacyChat.replaceName(none, "a.b", "You"));
    }

    @Test void the_nick_reaches_chat_tab_and_nametag_only_for_the_own_name() {
        core.activeProfile().module("nick_hider").setOption("nick", "Ghost");
        enable("nick_hider");
        assertEquals("<Ghost> hi",
                LegacyChat.decorate(core, null, new LiteralText("<Steve> hi"), "Steve").asUnformattedString());
        String tab = "\u00a7aSteve";
        assertEquals("\u00a7aGhost", LegacyChat.tabName(core, tab, true, "Steve"));
        assertSame(LegacyChat.tabName(core, tab, true, "Steve"), LegacyChat.tabName(core, tab, true, "Steve"));
        assertSame(tab, LegacyChat.tabName(core, tab, false, "Steve"), "another player's entry");
        assertEquals("Ghost", LegacyChat.nametag(core, "Steve", true, "Steve"));
        assertSame("Steve", LegacyChat.nametag(core, "Steve", false, "Steve"));
    }

    /**
     * The game builds the tab name and the nametag text anew in every frame (equal text, a new string). With the nick
     * hider on, answering such a frame allocates nothing more once the name was replaced: the cache compares by
     * content, not by reference.
     */
    @Test void a_name_the_game_builds_anew_each_frame_allocates_nothing() {
        core.activeProfile().module("nick_hider").setOption("nick", "Ghost");
        enable("nick_hider");
        String[] tabs = new String[16];
        String[] tags = new String[16];
        for (int i = 0; i < tabs.length; i++) {
            tabs[i] = new String("§a[VIP] Steve§r");
            tags[i] = new String("§aSteve§r");
        }
        for (int i = 0; i < 2000; i++) {
            LegacyChat.tabName(core, tabs[i & 15], true, "Steve");
            LegacyChat.nametag(core, tags[i & 15], true, "Steve");
        }
        com.sun.management.ThreadMXBean mx =
                (com.sun.management.ThreadMXBean) java.lang.management.ManagementFactory.getThreadMXBean();
        long thread = Thread.currentThread().getId();
        long before = mx.getThreadAllocatedBytes(thread);
        for (int i = 0; i < 2000; i++) {
            LegacyChat.tabName(core, tabs[i & 15], true, "Steve");
            LegacyChat.nametag(core, tags[i & 15], true, "Steve");
        }
        long allocated = mx.getThreadAllocatedBytes(thread) - before;
        // The JIT adds a one-off of a few KB; one allocation per frame would be over 30 KB.
        assertTrue(allocated < 8192, "allocated " + allocated + " bytes in 2000 frames (tab and nametag)");
        assertEquals("§a[VIP] Ghost§r", LegacyChat.tabName(core, tabs[3], true, "Steve"));
        assertEquals("§aGhost§r", LegacyChat.nametag(core, tags[5], true, "Steve"));
    }

    @Test void a_changed_name_is_never_answered_from_the_cache() {
        core.activeProfile().module("nick_hider").setOption("nick", "Ghost");
        enable("nick_hider");
        assertEquals("Ghost", LegacyChat.tabName(core, "Steve", true, "Steve"));
        assertEquals("[MVP] Ghost", LegacyChat.tabName(core, "[MVP] Steve", true, "Steve"), "the server changed it");
        assertEquals("Steve", LegacyChat.tabName(core, "Steve", true, "Alex"), "another account");
        core.activeProfile().module("nick_hider").setOption("nick", "Shade");
        core.applyConfigForTest();
        assertEquals("Shade", LegacyChat.tabName(core, "Steve", true, "Steve"), "a new nick");
        assertEquals("Shade", LegacyChat.nametag(core, "Steve", true, "Steve"));
    }

    @Test void the_own_nametag_shows_in_third_person_only() {
        assertFalse(LegacyChat.showOwnName(core, false, true, 1, false, false), "tweak off");
        enable("nametags");
        assertTrue(LegacyChat.showOwnName(core, false, true, 1, false, false));
        assertTrue(LegacyChat.showOwnName(core, false, true, 2, false, false), "front view");
        assertFalse(LegacyChat.showOwnName(core, false, true, 0, false, false), "first person");
        assertFalse(LegacyChat.showOwnName(core, false, true, 1, true, false), "invisible");
        assertFalse(LegacyChat.showOwnName(core, false, true, 1, false, true), "HUD hidden");
        assertFalse(LegacyChat.showOwnName(core, false, false, 1, false, false), "not the own player");
        assertTrue(LegacyChat.showOwnName(core, true, false, 0, false, false), "the game's own yes stays");
    }

    // ---- M6 security review ----

    /** The chat as the mixin offers it: counts rebuilds, keeps the newest stored line. */
    static final class FakeChat implements LegacyChat.ChatAccess {
        int refreshes;
        int drops;
        Text newest;

        @Override public void hengst$refresh() { refreshes++; }

        @Override public boolean hengst$dropNewest(Text line) {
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
        Text msg = new LiteralText(repeat('w', 20_000));
        for (int i = 0; i < 1000; i++) {
            chat.newest = LegacyChat.decorate(core, chat, msg, "Steve");
        }
        assertEquals(0, chat.refreshes, "no rebuild of the whole history per stacked line");
        assertEquals(999, chat.drops);
        assertTrue(chat.newest.asUnformattedString().endsWith(" (x1000)"), "the count still runs");
    }

    @Test void typing_in_the_search_bar_rebuilds_at_most_once_per_tick() {
        enable("chat");
        FakeChat chat = new FakeChat();
        for (String q : new String[] {"f", "fo", "fox", "foxe", "foxes"}) LegacyChat.onQuery(core, q);
        assertEquals(0, chat.refreshes, "no rebuild per keystroke");
        LegacyChat.tick(core, chat);
        assertEquals(1, chat.refreshes);
        LegacyChat.tick(core, chat);
        assertEquals(1, chat.refreshes, "nothing changed since");
        assertFalse(LegacyChat.shown(core, new LiteralText("the dog")), "the filter already uses the new query");
    }

    @Test void a_reopened_or_resized_search_field_shows_the_active_query() {
        enable("chat");
        assertEquals("", LegacyChat.searchText(core));
        LegacyChat.onQuery(core, "Fox");
        assertEquals("fox", LegacyChat.searchText(core), "field and filter stay in step");
    }

    @Test void long_lines_are_read_only_up_to_the_line_limit() {
        Text big = new LiteralText(repeat('a', 50_000)).append(new LiteralText(repeat('b', 50_000)));
        assertEquals(io.github.clemensjl.hengst.mod.common.chat.ChatText.MAX_LINE, LegacyChat.plainOf(big).length());
        assertEquals("ab", LegacyChat.plainOf(new LiteralText("a§cb")));
    }

    @Test void the_own_name_is_replaced_across_parts_through_codes_and_in_any_case() {
        Formatting[] colors = {Formatting.RED, Formatting.GOLD, Formatting.YELLOW, Formatting.GREEN, Formatting.AQUA};
        String name = "sTeVe";
        Text msg = new LiteralText("<");
        for (int i = 0; i < 5; i++) {
            msg.append(new LiteralText(name.substring(i, i + 1)).setStyle(new Style().setFormatting(colors[i])));
        }
        msg.append(new LiteralText("> hi S§ct§de§ev§fe"));
        Text out = LegacyChat.replaceName(msg, "Steve", "You");
        assertEquals("<You> hi You§c§d§e§f", out.asUnformattedString());
        boolean red = false;
        for (Text part : out) {
            if (part.computeValue().equals("You") && part.getStyle().getColor() == Formatting.RED) red = true;
        }
        assertTrue(red, "the nick takes the first letter's style");
    }

    @Test void a_failing_chat_hook_keeps_the_games_behaviour() {
        enable("chat");
        core.chatTweak().setQuery("fox");
        // No core is installed in unit tests: every guarded hook fails inside and must answer as the game does.
        assertTrue(LegacyChat.onShown(new LiteralText("the dog")), "a failure hides nothing");
        assertEquals(100, LegacyChat.onHistory(100), "a failure keeps the game's length");
        org.junit.jupiter.api.Assertions.assertDoesNotThrow(() -> LegacyChat.onCleared());
        org.junit.jupiter.api.Assertions.assertNull(LegacyChat.onSearchInit(null, 240), "no search field, the chat as before");
        org.junit.jupiter.api.Assertions.assertDoesNotThrow(() -> LegacyChat.onSearchRender(null, null));
        assertTrue(HengstLegacyMod.ENABLED, "a runtime failure does not switch the mod off");
    }
}
