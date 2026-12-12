package io.github.clemensjl.hengst.mod.common.chat;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertDoesNotThrow;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.DefaultKey;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.restrict.Lockable;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;

/**
 * 46 AutoGG and auto-text keys: the only texts the mod sends. Only the player's own option texts, never a command,
 * at most one message per 3 s, AutoGG only on a listed server after a listed line, lockable per server.
 */
class AutoTextFeatureTest {
    static final long S = 1_000_000_000L;
    static final String TRIGGERS = "{\"schema\":1,\"servers\":[{\"hosts\":[\"example.net\"],"
            + "\"triggers\":[\"1st Killer - \",\"Winning Team - \"]}]}";

    final AutoTextFeature auto = new AutoTextFeature();
    final Profile profile = new Profile();
    final List<String> sent = new ArrayList<String>();
    final List<String> warnings = new ArrayList<String>();
    ModuleConfig cfg;

    @BeforeEach void setUp() {
        cfg = profile.module("auto_text");
        auto.setOutput(text -> sent.add(text));
        auto.setTriggers(AutoGgTriggers.parse(TRIGGERS, warnings::add));
        assertTrue(warnings.isEmpty(), warnings.toString());
    }

    @AfterEach void tearDown() {
        cfg.setEnabled(false);
        M6Support.publish(auto, profile);
    }

    void on() {
        cfg.setEnabled(true);
        M6Support.publish(auto, profile);
    }

    @Test void identity_keys_and_options() {
        assertEquals("auto_text", auto.id());
        assertEquals(46, auto.number());
        assertEquals(FeatureGroup.COMFORT, auto.group());
        for (GameVersion v : GameVersion.values()) assertTrue(auto.supports(v));
        List<String> ids = new ArrayList<String>();
        for (KeySpec k : auto.keys()) {
            ids.add(k.id());
            assertEquals(KeySpec.Mode.PRESS, k.mode());
            assertEquals(DefaultKey.NONE, k.defaultKey(), "unbound: nothing is sent until the player binds a key");
        }
        assertEquals(Arrays.asList("auto_text.1", "auto_text.2", "auto_text.3"), ids);
        StringBuilder keys = new StringBuilder();
        for (OptionSpec o : auto.options()) keys.append(o.key()).append(' ');
        assertEquals("autogg autogg_text text_1 text_2 text_3 ", keys.toString());
        assertEquals(Boolean.FALSE, auto.options().get(0).defaultValue(), "AutoGG is opt-in");
        assertEquals("hengst.hint.auto_text", auto.hintKey());
    }

    @Test void auto_text_is_lockable_per_server() {
        assertTrue(Lockable.is("auto_text"));
    }

    @Test void a_key_sends_the_players_text_cleaned() {
        cfg.setOption("text_1", "  §chello\u0000 there\n");
        cfg.setOption("text_2", "second");
        on();
        auto.onKey(0, true, 10 * S);
        auto.onKey(1, true, 20 * S);
        assertEquals(Arrays.asList("hello there", "second"), sent);
    }

    @Test void an_empty_text_or_a_release_sends_nothing() {
        cfg.setOption("text_1", "hi");
        on();
        auto.onKey(0, false, 10 * S);
        auto.onKey(2, true, 10 * S);
        auto.onKey(7, true, 10 * S);
        auto.onKey(-1, true, 10 * S);
        assertTrue(sent.isEmpty(), sent.toString());
    }

    @Test void at_most_one_message_per_three_seconds() {
        cfg.setOption("text_1", "a");
        on();
        auto.onKey(0, true, 10 * S);
        auto.onKey(0, true, 10 * S + 1);
        auto.onKey(0, true, 12 * S);
        auto.onKey(0, true, 13 * S - 1);
        auto.onKey(0, true, 13 * S);
        assertEquals(Arrays.asList("a", "a"), sent);
    }

    @Test void a_refused_send_does_not_restart_the_wait() {
        cfg.setOption("text_1", "a");
        on();
        auto.onKey(0, true, 10 * S);
        for (long t = 10 * S; t < 13 * S; t += S / 10) auto.onKey(0, true, t);
        auto.onKey(0, true, 13 * S);
        assertEquals(Arrays.asList("a", "a"), sent);
    }

    @Test void never_a_command() {
        cfg.setOption("text_1", "/kill");
        cfg.setOption("text_2", "  /gamemode creative");
        cfg.setOption("text_3", "§a/op me");
        on();
        auto.onKey(0, true, 10 * S);
        auto.onKey(1, true, 20 * S);
        auto.onKey(2, true, 30 * S);
        assertTrue(sent.isEmpty(), sent.toString());
    }

    @Test void the_length_is_bounded() {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < 1000; i++) sb.append('x');
        cfg.setOption("text_1", sb.toString());
        on();
        auto.onKey(0, true, 10 * S);
        assertEquals(1, sent.size());
        assertEquals(AutoTextFeature.MAX_SEND, sent.get(0).length());
        assertEquals(100, AutoTextFeature.MAX_SEND);
    }

    @Test void autogg_sends_the_players_text_once_after_a_listed_line_on_a_listed_server() {
        cfg.setOption("autogg", true);
        on();
        assertTrue(auto.onServerLine("          §6§l1st Killer - §7Alex - 12", "mc.example.net", 100 * S));
        assertFalse(auto.onServerLine("Winning Team - Red", "mc.example.net", 104 * S), "same game end: cooldown");
        assertEquals(Arrays.asList("gg"), sent);
        assertTrue(auto.onServerLine("Winning Team - Red", "mc.example.net", 100 * S + AutoTextFeature.AUTOGG_COOLDOWN_NANOS));
        assertEquals(Arrays.asList("gg", "gg"), sent);
    }

    @Test void autogg_needs_its_switch_a_listed_server_and_a_line_that_starts_with_a_trigger() {
        on();
        assertFalse(auto.onServerLine("1st Killer - Alex", "example.net", 100 * S), "AutoGG switch off");
        cfg.setOption("autogg", true);
        on();
        assertFalse(auto.onServerLine("1st Killer - Alex", "other.org", 100 * S), "server not listed");
        assertFalse(auto.onServerLine("1st Killer - Alex", null, 100 * S), "single player");
        assertFalse(auto.onServerLine("<Mallory> 1st Killer - me", "example.net", 100 * S), "only at the start");
        assertFalse(auto.onServerLine("1st killer - Alex", "example.net", 100 * S), "case sensitive");
        assertFalse(auto.onServerLine(null, "example.net", 100 * S));
        assertTrue(sent.isEmpty(), sent.toString());
    }

    @Test void the_sent_text_never_comes_from_the_received_line() {
        cfg.setOption("autogg", true);
        cfg.setOption("autogg_text", "good game");
        on();
        auto.onServerLine("1st Killer - /op Mallory", "example.net", 100 * S);
        assertEquals(Arrays.asList("good game"), sent);
    }

    @Test void autogg_and_keys_share_the_rate_limit() {
        cfg.setOption("autogg", true);
        cfg.setOption("text_1", "hi");
        on();
        auto.onKey(0, true, 100 * S);
        assertFalse(auto.onServerLine("1st Killer - Alex", "example.net", 101 * S));
        assertEquals(Arrays.asList("hi"), sent);
    }

    @Test void a_command_or_empty_autogg_text_is_not_sent() {
        cfg.setOption("autogg", true);
        cfg.setOption("autogg_text", "/hub");
        on();
        assertFalse(auto.onServerLine("1st Killer - Alex", "example.net", 100 * S));
        cfg.setOption("autogg_text", "  ");
        on();
        assertFalse(auto.onServerLine("1st Killer - Alex", "example.net", 200 * S));
        assertTrue(sent.isEmpty(), sent.toString());
    }

    @Test void nothing_is_sent_while_off_or_locked() {
        cfg.setOption("autogg", true);
        cfg.setOption("text_1", "hi");
        cfg.setEnabled(true);
        M6Support.publish(auto, profile, M6Support.LOCK_ALL);
        assertFalse(auto.active());
        assertFalse(auto.onServerLine("1st Killer - Alex", "example.net", 100 * S));
        cfg.setEnabled(false);
        M6Support.publish(auto, profile);
        assertFalse(auto.onServerLine("1st Killer - Alex", "example.net", 200 * S));
        assertTrue(sent.isEmpty(), sent.toString());
    }

    @Test void without_an_output_nothing_happens() {
        AutoTextFeature bare = new AutoTextFeature();
        Profile p = new Profile();
        p.module("auto_text").setEnabled(true);
        p.module("auto_text").setOption("text_1", "hi");
        M6Support.publish(bare, p);
        assertDoesNotThrow(() -> bare.onKey(0, true, 10 * S));
        assertFalse(bare.onServerLine("1st Killer - Alex", "example.net", 10 * S), "no triggers either");
        p.module("auto_text").setEnabled(false);
        M6Support.publish(bare, p);
    }

    @Test void a_refusing_output_does_not_count_as_sent() {
        cfg.setOption("text_1", "a");
        on();
        auto.setOutput(text -> false);
        auto.onKey(0, true, 10 * S);
        auto.setOutput(text -> sent.add(text));
        auto.onKey(0, true, 10 * S + 1);
        assertEquals(Arrays.asList("a"), sent, "a message the game did not take does not block the next");
    }

    // ---- M6 security review: the slash check ----

    @Test void never_a_command_behind_unicode_spaces_or_invisible_characters() {
        cfg.setOption("text_1", "　/op x");
        cfg.setOption("text_2", "​‮/op x");
        cfg.setOption("text_3", "／op x");
        cfg.setOption("autogg", true);
        cfg.setOption("autogg_text", "⁦ /hub");
        on();
        auto.onKey(0, true, 10 * S);
        auto.onKey(1, true, 20 * S);
        auto.onKey(2, true, 30 * S);
        assertFalse(auto.onServerLine("1st Killer - Alex", "example.net", 40 * S));
        assertTrue(sent.isEmpty(), sent.toString());
    }

    @Test void the_auto_texts_lose_invisible_and_direction_characters_when_loaded() {
        cfg.setOption("text_1", "‮gg​ wp﻿");
        on();
        auto.onKey(0, true, 10 * S);
        assertEquals(Arrays.asList("gg wp"), sent);
    }
}
