package io.github.clemensjl.hengst.mod.common.chat;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.testutil.FakeWallClock;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;

class ChatTweakTest {
    final FakeWallClock clock = new FakeWallClock();
    final ChatTweak chat = new ChatTweak(clock);
    final Profile profile = new Profile();
    ModuleConfig cfg;

    @BeforeEach void setUp() {
        cfg = profile.module("chat");
        M6Support.publish(chat, profile);
    }

    @AfterEach void tearDown() {
        cfg.setEnabled(false);
        M6Support.publish(chat, profile);
    }

    void on() {
        cfg.setEnabled(true);
        chat.onConfigChanged(cfg);
        M6Support.publish(chat, profile);
    }

    OptionSpec spec(String key) {
        for (OptionSpec s : chat.options()) {
            if (s.key().equals(key)) return s;
        }
        throw new AssertionError(key);
    }

    @Test void identity() {
        assertEquals("chat", chat.id());
        assertEquals(42, chat.number());
        assertEquals(FeatureGroup.COMFORT, chat.group());
        for (GameVersion v : GameVersion.values()) assertTrue(chat.supports(v));
    }

    @Test void the_timestamp_is_local_time_and_only_while_on() {
        clock.utcMillis = 13L * 3600_000 + 5 * 60_000 + 9_000; // 13:05:09 UTC
        clock.offset = 3600_000;
        assertEquals("", chat.prefix(), "off: nothing");
        cfg.setOption("timestamps", true);
        on();
        assertEquals("[14:05] ", chat.prefix());
        cfg.setOption("seconds", true);
        chat.onConfigChanged(cfg);
        assertEquals("[14:05:09] ", chat.prefix());
        clock.offset = -14 * 3600_000; // 23:05:09 the day before
        assertEquals("[23:05:09] ", chat.prefix());
    }

    @Test void the_timestamp_can_be_switched_off_on_its_own() {
        on();
        assertEquals("", chat.prefix());
    }

    @Test void identical_lines_in_a_row_are_counted() {
        on();
        assertEquals(1, chat.stack("hi"));
        assertEquals(2, chat.stack("hi"));
        assertEquals(3, chat.stack("hi"));
        assertEquals(1, chat.stack("other"));
        assertEquals(1, chat.stack("hi"));
        chat.resetStack();
        assertEquals(1, chat.stack("hi"));
        assertEquals(" (x3)", ChatTweak.countSuffix(3));
    }

    @Test void stacking_off_or_feature_off_counts_nothing() {
        assertEquals(1, chat.stack("hi"));
        assertEquals(1, chat.stack("hi"));
        cfg.setOption("stack", false);
        on();
        assertEquals(1, chat.stack("hi"));
        assertEquals(1, chat.stack("hi"));
    }

    @Test void empty_lines_are_never_stacked() {
        on();
        assertEquals(1, chat.stack(""));
        assertEquals(1, chat.stack(""));
    }

    @Test void the_count_is_bounded() {
        on();
        int n = 0;
        for (int i = 0; i < 20_000; i++) n = chat.stack("spam");
        assertEquals(ChatTweak.MAX_COUNT, n);
    }

    @Test void history_is_the_games_while_off_and_the_option_while_on() {
        assertEquals(100, chat.history(100));
        on();
        assertEquals(300, chat.history(100));
        cfg.setOption("history", 100_000);
        chat.onConfigChanged(cfg);
        assertEquals(1000, chat.history(100), "clamped to the option's range");
        assertEquals(1000, (int) spec("history").max());
    }

    @Test void the_search_query_is_literal_lower_case_and_bounded() {
        on();
        assertTrue(chat.shown("anything"), "empty query shows everything");
        assertTrue(chat.setQuery("§cHeLLo\u0000"));
        assertEquals("hello", chat.query());
        assertFalse(chat.setQuery("hello"), "unchanged");
        assertTrue(chat.shown("<Steve> hello there"));
        assertFalse(chat.shown("<Steve> bye"));
        assertTrue(chat.setQuery(".*"));
        assertFalse(chat.shown("<Steve> bye"), "never a regex");
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < 1000; i++) sb.append('q');
        chat.setQuery(sb.toString());
        assertEquals(ChatTweak.MAX_QUERY, chat.query().length());
        assertTrue(chat.setQuery(null));
        assertEquals("", chat.query());
    }

    @Test void the_search_filters_nothing_while_off() {
        chat.setQuery("zzz");
        assertTrue(chat.shown("abc"), "feature off");
        cfg.setOption("search", false);
        on();
        assertTrue(chat.shown("abc"), "search bar off");
        assertFalse(chat.searchBar());
    }

    @Test void nothing_is_stored_but_the_options() {
        on();
        chat.setQuery("secret");
        chat.stack("line");
        StringBuilder keys = new StringBuilder();
        for (OptionSpec s : chat.options()) keys.append(s.key()).append(' ');
        assertEquals("timestamps seconds stack search history ", keys.toString(),
                "query, lines and counts are never options, so never written to the profile");
        assertSame(Boolean.FALSE, spec("timestamps").defaultValue());
    }

    // ---- M6 security review: bounded rebuilds and compares ----

    @Test void typing_a_query_asks_for_at_most_one_rebuild_until_the_adapter_takes_it() {
        on();
        assertFalse(chat.takeRefresh());
        for (String q : new String[] {"f", "fo", "fox", "foxe", "foxes"}) chat.setQuery(q);
        assertTrue(chat.takeRefresh(), "five keystrokes, one rebuild");
        assertFalse(chat.takeRefresh());
        chat.setQuery("foxes");
        assertFalse(chat.takeRefresh(), "unchanged query");
        chat.setQuery("");
        assertTrue(chat.takeRefresh());
    }

    @Test void a_lock_or_switch_off_with_a_query_asks_for_a_rebuild() {
        on();
        chat.setQuery("fox");
        chat.takeRefresh();
        chat.onGateChanged(false);
        assertEquals("", chat.query());
        assertTrue(chat.takeRefresh(), "the hidden lines come back");
        chat.onGateChanged(true);
        assertFalse(chat.takeRefresh(), "no query, nothing to rebuild");
    }

    @Test void long_lines_are_compared_and_searched_only_up_to_the_line_limit() {
        on();
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < ChatText.MAX_LINE + 1000; i++) sb.append('a');
        String a = sb.toString() + "x";
        String b = sb.toString() + "y";
        assertEquals(1, chat.stack(a));
        assertEquals(2, chat.stack(b), "only the first MAX_LINE characters count");
        chat.setQuery("x");
        assertFalse(chat.shown(a), "the query is past the limit");
        assertTrue(chat.shown("aaax"));
        chat.setQuery("AAAX");
        assertTrue(chat.shown("bAaAxb"), "still case-insensitive");
    }
}
