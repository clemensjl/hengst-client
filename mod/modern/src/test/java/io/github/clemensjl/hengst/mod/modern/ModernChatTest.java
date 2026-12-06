package io.github.clemensjl.hengst.mod.modern;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.mojang.blaze3d.platform.InputConstants;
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
}
