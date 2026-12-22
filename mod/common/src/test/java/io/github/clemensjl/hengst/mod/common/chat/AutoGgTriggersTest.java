package io.github.clemensjl.hengst.mod.common.chat;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.util.ArrayList;
import java.util.List;
import org.junit.jupiter.api.Test;

/** The shipped AutoGG trigger list: read with fixed limits, matched literally as a line start, never as a pattern. */
class AutoGgTriggersTest {
    final List<String> warnings = new ArrayList<String>();

    AutoGgTriggers parse(String json) {
        return AutoGgTriggers.parse(json, warnings::add);
    }

    static String list(String... entries) {
        return "{\"schema\":1,\"servers\":[" + String.join(",", entries) + "]}";
    }

    static String entry(String hosts, String triggers) {
        return "{\"hosts\":[" + hosts + "],\"triggers\":[" + triggers + "]}";
    }

    @Test void a_listed_host_and_its_subdomains_match_a_line_start() {
        AutoGgTriggers t = parse(list(entry("\"example.net\"", "\"1st Killer - \"")));
        assertTrue(warnings.isEmpty(), warnings.toString());
        assertEquals(1, t.serverCount());
        assertTrue(t.matches("example.net", "1st Killer - Alex"));
        assertTrue(t.matches("MC.Example.NET:25565", "   1st Killer - Alex"));
        assertFalse(t.matches("notexample.net", "1st Killer - Alex"));
        assertFalse(t.matches(null, "1st Killer - Alex"));
        assertFalse(t.matches("example.net", "x 1st Killer - Alex"));
        assertFalse(t.matches("example.net", null));
    }

    @Test void a_trigger_is_never_a_pattern() {
        AutoGgTriggers t = parse(list(entry("\"example.net\"", "\".* - \"")));
        assertFalse(t.matches("example.net", "anything - here"));
        assertTrue(t.matches("example.net", ".* - here"));
    }

    @Test void broken_files_give_no_triggers_and_one_warning() {
        for (String json : new String[] {null, "", "[]", "{", "{\"schema\":2,\"servers\":[]}", "{\"schema\":1}"}) {
            warnings.clear();
            AutoGgTriggers t = parse(json);
            assertEquals(0, t.serverCount(), String.valueOf(json));
            assertEquals(1, warnings.size(), String.valueOf(json) + " " + warnings);
        }
    }

    @Test void bad_entries_are_skipped_and_logged_short() {
        AutoGgTriggers t = parse(list(
                entry("\"Example.net\"", "\"gg - \""),
                entry("\"ok.net\"", "\"ab\""),
                entry("\"ok.net\"", "\"§a1st - \""),
                entry("\"ok.net\"", "\"bad\\u0000one - \""),
                "{\"hosts\":[\"ok.net\"]}",
                "17",
                entry("\"good.net\"", "\"Winner - \"")));
        assertEquals(1, t.serverCount());
        assertTrue(t.matches("good.net", "Winner - Red"));
        assertFalse(t.matches("ok.net", "ab"));
        assertTrue(warnings.size() <= 9, warnings.toString());
        for (String w : warnings) {
            assertTrue(w.length() < 200, w);
            for (char c : w.toCharArray()) assertTrue(c >= 0x20 && c < 0x7f, "printable: " + w);
        }
    }

    @Test void the_limits_hold() {
        StringBuilder big = new StringBuilder("{\"schema\":1,\"servers\":[],\"pad\":\"");
        while (big.length() <= AutoGgTriggers.MAX_BYTES) big.append('x');
        big.append("\"}");
        warnings.clear();
        assertEquals(0, parse(big.toString()).serverCount());

        StringBuilder many = new StringBuilder();
        for (int i = 0; i < AutoGgTriggers.MAX_SERVERS + 10; i++) {
            if (i > 0) many.append(',');
            many.append(entry("\"s" + i + ".net\"", "\"Winner - \""));
        }
        assertEquals(AutoGgTriggers.MAX_SERVERS, parse(list(many.toString())).serverCount());

        StringBuilder trig = new StringBuilder();
        for (int i = 0; i < AutoGgTriggers.MAX_TRIGGERS + 5; i++) {
            if (i > 0) trig.append(',');
            trig.append("\"Trigger ").append(i).append(" - \"");
        }
        AutoGgTriggers t = parse(list(entry("\"a.net\"", trig.toString())));
        assertTrue(t.matches("a.net", "Trigger " + (AutoGgTriggers.MAX_TRIGGERS - 1) + " - x"));
        assertFalse(t.matches("a.net", "Trigger " + AutoGgTriggers.MAX_TRIGGERS + " - x"));

        StringBuilder longTrigger = new StringBuilder();
        for (int i = 0; i <= AutoGgTriggers.MAX_TRIGGER; i++) longTrigger.append('y');
        assertEquals(0, parse(list(entry("\"b.net\"", "\"" + longTrigger + "\""))).serverCount());
    }

    @Test void a_huge_line_is_matched_without_trouble() {
        AutoGgTriggers t = parse(list(entry("\"example.net\"", "\"Winner - \"")));
        StringBuilder sb = new StringBuilder();
        for (int i = 0; i < 1_000_000; i++) sb.append(' ');
        assertFalse(t.matches("example.net", sb.toString()));
        assertTrue(t.matches("example.net", sb + "Winner - x"), "leading spaces are skipped before the limit");
    }

    @Test void the_shipped_list_loads_without_warnings() {
        AutoGgTriggers shipped = AutoGgTriggers.loadShipped(warnings::add);
        assertTrue(warnings.isEmpty(), warnings.toString());
        assertTrue(shipped.serverCount() >= 1);
        assertTrue(shipped.matches("mc.hypixel.net", "1st Killer - Alex"));
    }
}
