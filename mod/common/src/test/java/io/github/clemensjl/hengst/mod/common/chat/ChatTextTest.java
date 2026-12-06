package io.github.clemensjl.hengst.mod.common.chat;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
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
                "a formatting code at the start does not hide the name");
        assertEquals("You", ChatText.replaceName("steve", "Steve", "You"),
                "account names are unique ignoring case, so any case is the own name");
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

    // ---- M6 security review: nick hider, slash check, bounded work ----

    @Test void replaceName_ignores_case_but_keeps_the_whole_word_rule() {
        assertEquals("<You> hi You", ChatText.replaceName("<steve> hi STEVE", "Steve", "You"));
        assertEquals("Steve2 steve_ xSTEVE", ChatText.replaceName("Steve2 steve_ xSTEVE", "Steve", "You"),
                "a digit or underscore after the name, or a name character before it, makes another account name");
    }

    @Test void replaceName_sees_through_formatting_codes_inside_the_name() {
        assertEquals("§aYou§b§c§d§e!", ChatText.replaceName("§aS§bt§ce§dv§ee!", "Steve", "You"),
                "the codes inside the name stay after the nick, so the text after it keeps its colour");
        assertEquals("<You§l>", ChatText.replaceName("<sT§lEvE>", "Steve", "You"));
        assertEquals("Ste§cve2", ChatText.replaceName("Ste§cve2", "Steve", "You"));
    }

    @Test void a_formatting_code_is_no_word_boundary_around_the_name() {
        assertEquals("X§cSteve", ChatText.replaceName("X§cSteve", "Steve", "You"), "a longer name, code before");
        assertEquals("Steve§c1", ChatText.replaceName("Steve§c1", "Steve", "You"), "a longer name, code after");
        assertEquals("Steve§a§b_", ChatText.replaceName("Steve§a§b_", "Steve", "You"), "several codes after");
        assertEquals("x§a§bSte§cve§d2", ChatText.replaceName("x§a§bSte§cve§d2", "Steve", "You"), "both sides");
        assertEquals("<§aYou§r>", ChatText.replaceName("<§aSteve§r>", "Steve", "You"), "codes around a whole name");
        assertEquals("§aYou§c!", ChatText.replaceName("§aSteve§c!", "Steve", "You"));
        assertNull(ChatText.replaceNameAcross(new String[] {"X§c", "Steve"}, "Steve", "You"), "across parts too");
        assertNull(ChatText.replaceNameAcross(new String[] {"Steve§", "c1"}, "Steve", "You"));
    }

    @Test void codes_after_a_name_are_read_a_bounded_number_of_times() {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < 2_000; i++) {
            sb.append(" Steve");
            for (int k = 0; k < 50; k++) sb.append("§a");
            sb.append('x');
        }
        Counting text = new Counting(sb.toString());
        ChatText.findName(text, "Steve");
        assertTrue(text.reads <= 20L * text.length() + 64, text.reads + " reads for " + text.length());
    }

    @Test void replaceNameAcross_replaces_a_name_split_over_parts() {
        String[] out = ChatText.replaceNameAcross(new String[] {"<", "S", "t", "E", "v", "e", "> hi"}, "Steve", "You");
        assertArrayEquals(new String[] {"<", "You", "", "", "", "", "> hi"}, out,
                "a gradient name (one part per letter): the nick takes the first letter's part");
        assertArrayEquals(new String[] {"a You", " b"},
                ChatText.replaceNameAcross(new String[] {"a Ste", "ve b"}, "Steve", "You"));
        assertArrayEquals(new String[] {"You", "", " and ", "You"},
                ChatText.replaceNameAcross(new String[] {"St", "eve", " and ", "steve"}, "Steve", "You"));
        assertNull(ChatText.replaceNameAcross(new String[] {"<Ste", "vey>"}, "Steve", "You"), "nothing matched");
        assertNull(ChatText.replaceNameAcross(new String[] {"Steve"}, "a.b", "You"));
        assertNull(ChatText.replaceNameAcross(new String[] {"Steve"}, "Steve", null));
    }

    @Test void finding_the_name_is_linear_in_the_text() {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < 20_000; i++) sb.append("Stev§a§b§c§d");
        for (int i = 0; i < 20_000; i++) sb.append("SteveX");
        Counting text = new Counting(sb.toString());
        ChatText.findName(text, "Steve");
        assertTrue(text.reads <= 20L * text.length() + 64, text.reads + " reads for " + text.length());
    }

    @Test void a_command_is_found_behind_spaces_and_invisible_characters() {
        for (String s : new String[] {"/op x", "　/op x", " \t/op x", " /op x", " /op x", "​/op x",
                "‎/op x", "‮/op x", "⁦/op x", "⁠/op x", "﻿/op x", "／op x",
                "　​﻿／op x", "\u0001/op x"}) {
            assertTrue(ChatText.looksLikeCommand(s), escape(s));
        }
        for (String s : new String[] {"gg", "a /op x", "", "　", "g/g", "​"}) {
            assertFalse(ChatText.looksLikeCommand(s), escape(s));
        }
        assertFalse(ChatText.looksLikeCommand(null));
    }

    @Test void clean_drops_invisible_and_direction_characters_and_unicode_spaces_at_the_ends() {
        assertEquals("gg", ChatText.clean("​g‮g﻿", 10));
        assertEquals("Ghost", ChatText.clean("⁦Gh‍ost⁩", 16));
        assertEquals("/op x", ChatText.clean("　 /op x　", 20));
        assertEquals("a　b", ChatText.clean("a　b", 10), "spaces inside stay");
    }

    @Test void searching_is_linear_in_the_line() {
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < ChatText.MAX_LINE; i++) sb.append('a');
        StringBuilder q = new StringBuilder();
        for (int i = 0; i < 63; i++) q.append('a');
        String query = q.append('b').toString();
        Counting line = new Counting(sb.toString());
        assertFalse(ChatText.containsLower(line, query, ChatText.searchTable(query)));
        assertTrue(line.reads <= 2L * line.length(), line.reads + " reads for " + line.length());
        assertTrue(ChatText.containsLower("xxAaAb", "aab", ChatText.searchTable("aab")));
        assertTrue(ChatText.containsLower("anything", "", ChatText.searchTable("")));
    }

    static String escape(String s) {
        StringBuilder sb = new StringBuilder();
        for (char c : s.toCharArray()) sb.append(c < 0x7f && c >= 0x20 ? String.valueOf(c) : String.format("\\u%04x", (int) c));
        return sb.toString();
    }

    /** A text that counts how often a character is read. */
    static final class Counting implements CharSequence {
        final String s;
        long reads;

        Counting(String s) {
            this.s = s;
        }

        @Override public int length() { return s.length(); }
        @Override public char charAt(int i) { reads++; return s.charAt(i); }
        @Override public CharSequence subSequence(int a, int b) { return s.subSequence(a, b); }
        @Override public String toString() { return s; }
    }
}
