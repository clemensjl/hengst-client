package io.github.clemensjl.hengst.mod.common.chat;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import org.junit.jupiter.api.Test;

/** Text from other players and the server: stripped, bounded, compared literally, never interpreted. */
class ChatTextTest {
    @Test void plain_strips_formatting_codes_and_control_characters() {
        assertEquals("Hello world", ChatText.plain("§aHello §l§kworld§r"));
        assertEquals("ab", ChatText.plain("a\u0000\u0007\n\r\t\u001b\u007f\u0085b"));
        assertEquals("a", ChatText.plain("a§"), "a trailing section sign is dropped");
        assertEquals("", ChatText.plain(null));
    }

    @Test void plain_returns_a_clean_string_as_it_is() {
        String s = "already clean";
        assertSame(s, ChatText.plain(s));
    }

    @Test void plain_is_bounded() {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < 100_000; i++) sb.append('x');
        assertEquals(ChatText.MAX_LINE, ChatText.plain(sb.toString()).length());
        sb.setLength(0);
        for (int i = 0; i < 100_000; i++) sb.append("§a");
        assertEquals("", ChatText.plain(sb.toString()));
    }

    @Test void clean_is_for_text_the_mod_sends_or_stores_trimmed_bounded_and_without_codes() {
        assertEquals("gg wp", ChatText.clean("  §cgg\u0000 wp\n ", 100));
        assertEquals("abc", ChatText.clean("abcdef", 3));
        assertEquals("", ChatText.clean(null, 10));
        assertEquals("", ChatText.clean("§§\u0001", 10));
        assertEquals("%s %n {0} ${x}", ChatText.clean("%s %n {0} ${x}", 100), "no format or template meaning");
    }

    @Test void clean_drops_lone_surrogates_and_keeps_pairs_whole() {
        assertEquals("ab", ChatText.clean("a\ud800b", 10));
        assertEquals("a😀", ChatText.clean("a😀", 10));
        assertEquals("a", ChatText.clean("a😀", 2), "a pair is never cut in half");
    }

    @Test void containsIgnoreCase_is_a_literal_search() {
        assertTrue(ChatText.containsIgnoreCase("Hello World", "world"));
        assertTrue(ChatText.containsIgnoreCase("anything", ""));
        assertFalse(ChatText.containsIgnoreCase("Hello", ".*"));
        assertTrue(ChatText.containsIgnoreCase("a.*b", ".*"));
        assertFalse(ChatText.containsIgnoreCase("ab", "[ab]"));
        assertFalse(ChatText.containsIgnoreCase("short", "longer than"));
    }

    @Test void replaceName_replaces_whole_names_only() {
        assertEquals("<You> hi You", ChatText.replaceName("<Steve> hi Steve", "Steve", "You"));
        assertEquals("Steve2 xSteve", ChatText.replaceName("Steve2 xSteve", "Steve", "You"));
        assertEquals("§aYou§r", ChatText.replaceName("§aSteve§r", "Steve", "You"),
                "a formatting code before the name is a boundary");
        assertEquals("steve", ChatText.replaceName("steve", "Steve", "You"), "case sensitive like the name itself");
    }

    @Test void replaceName_returns_the_same_string_when_nothing_changes() {
        String s = "no name here";
        assertSame(s, ChatText.replaceName(s, "Steve", "You"));
        assertSame(s, ChatText.replaceName(s, null, "You"));
        assertSame(s, ChatText.replaceName(s, "Steve", null));
    }

    @Test void replaceName_takes_only_valid_player_names() {
        assertTrue(ChatText.validName("Steve_01"));
        assertFalse(ChatText.validName(""));
        assertFalse(ChatText.validName("a.b"));
        assertFalse(ChatText.validName("12345678901234567"));
        assertFalse(ChatText.validName(null));
        String s = "a.b says hi";
        assertSame(s, ChatText.replaceName(s, "a.b", "You"), "a name that could be a pattern is not used");
    }

    @Test void replaceName_is_bounded_on_huge_input() {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < 20_000; i++) sb.append("Steve ");
        String out = ChatText.replaceName(sb.toString(), "Steve", "You");
        assertTrue(out.length() <= ChatText.MAX_LINE, "length " + out.length());
    }
}
