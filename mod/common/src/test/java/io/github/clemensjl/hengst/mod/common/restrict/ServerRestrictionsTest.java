package io.github.clemensjl.hengst.mod.common.restrict;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.FeatureCatalog;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.json.Json;
import io.github.clemensjl.hengst.mod.common.json.JsonObjects;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.io.InputStream;
import java.io.ByteArrayOutputStream;
import java.nio.charset.StandardCharsets;
import java.time.LocalDate;
import java.util.ArrayList;
import java.util.EnumSet;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import org.junit.jupiter.api.Test;

/** Spec 9.2 and 9.3: the shipped list, read with limits; it can only lock lockable features, and only on its servers. */
class ServerRestrictionsTest {
    static final Feature FREELOOK = feature("freelook", 24);
    static final Feature REACH = feature("reach", 13);
    static final Feature HITBOXES = feature("hitboxes", 36);
    static final Feature FPS = feature("fps", 1);
    final List<String> warnings = new ArrayList<String>();

    static Feature feature(String id, int number) {
        return new Feature(id, number, FeatureGroup.HUD, EnumSet.allOf(GameVersion.class)) {};
    }

    ServerRestrictions parse(String json) {
        return ServerRestrictions.parse(json, warnings::add);
    }

    static String entry(String hosts, String deny) {
        return "{\"hosts\":[" + hosts + "],\"deny\":[" + deny + "],"
                + "\"source\":\"https://example.net/rules\",\"checked\":\"2026-12-06\"}";
    }

    static String list(String... entries) {
        return "{\"schema\":1,\"servers\":[" + String.join(",", entries) + "]}";
    }

    @Test void a_listed_host_and_its_subdomains_lock_the_denied_features_only() {
        ServerRestrictions r = parse(list(entry("\"example.net\"", "\"freelook\",\"reach\"")));
        assertTrue(r.restricted(FREELOOK, "example.net"));
        assertTrue(r.restricted(FREELOOK, "MC.Example.NET:25565"));
        assertTrue(r.restricted(REACH, "play.example.net."));
        assertFalse(r.restricted(HITBOXES, "mc.example.net"));
        assertFalse(r.restricted(FREELOOK, "notexample.net"));
        assertFalse(r.restricted(FREELOOK, "example.net.other.org"));
        assertFalse(r.restricted(FREELOOK, null), "single player and the main menu: no locks");
        assertTrue(warnings.isEmpty(), warnings.toString());
    }

    @Test void an_ip_entry_matches_only_the_same_ip() {
        ServerRestrictions r = parse(list(entry("\"203.0.113.7\",\"[2001:db8::1]\"", "\"freelook\"")));
        assertTrue(r.restricted(FREELOOK, "203.0.113.7:25565"));
        assertTrue(r.restricted(FREELOOK, "[2001:DB8::1]:25565"));
        assertFalse(r.restricted(FREELOOK, "203.0.113.70"));
        assertFalse(r.restricted(FREELOOK, "1.203.0.113.7"));
        assertFalse(r.restricted(FREELOOK, "[2001:db8::2]"));
    }

    @Test void features_outside_the_lockable_list_are_never_locked_and_unknown_ids_are_logged() {
        ServerRestrictions r = parse(list(entry("\"example.net\"", "\"fps\",\"no_such_feature\",\"freelook\"")));
        assertFalse(r.restricted(FPS, "example.net"), "fps is not lockable");
        assertTrue(r.restricted(FREELOOK, "example.net"));
        assertEquals(2, warnings.size(), warnings.toString());
        assertTrue(warnings.get(0).contains("fps"), warnings.get(0));
        assertTrue(warnings.get(1).contains("no_such_feature"), warnings.get(1));
    }

    @Test void duplicate_entries_and_duplicate_ids_are_harmless() {
        ServerRestrictions r = parse(list(entry("\"example.net\",\"example.net\"", "\"freelook\",\"freelook\""),
                entry("\"example.net\"", "\"reach\"")));
        assertTrue(r.restricted(FREELOOK, "example.net"));
        assertTrue(r.restricted(REACH, "example.net"), "both entries for the host count");
        assertEquals(new HashSet<String>(java.util.Arrays.asList("freelook", "reach")), r.deniedIds("example.net"));
    }

    @Test void empty_and_malformed_entries_are_skipped_with_a_warning_and_the_rest_stays() {
        ServerRestrictions r = parse(list(
                entry("", "\"freelook\""),
                entry("\"\"", "\"freelook\""),
                entry("\"bad host/..\"", "\"freelook\""),
                entry("\"Upper.Example\"", "\"freelook\""),
                entry("\"mc.example.net:25565\"", "\"freelook\""),
                entry("42", "\"freelook\""),
                entry("\"noids.example\"", ""),
                entry("\"numbers.example\"", "7"),
                "{\"hosts\":[\"nosource.example\"],\"deny\":[\"freelook\"],\"checked\":\"2026-12-06\"}",
                "{\"hosts\":[\"http.example\"],\"deny\":[\"freelook\"],\"source\":\"http://x.example\",\"checked\":\"2026-12-06\"}",
                "{\"hosts\":[\"date.example\"],\"deny\":[\"freelook\"],\"source\":\"https://x.example\",\"checked\":\"2026-13-40\"}",
                "{\"hosts\":[\"nodate.example\"],\"deny\":[\"freelook\"],\"source\":\"https://x.example\"}",
                "[]", "\"text\"", "null",
                entry("\"good.example\"", "\"freelook\"")));
        assertTrue(r.restricted(FREELOOK, "good.example"));
        for (String host : new String[] {"upper.example", "mc.example.net", "noids.example", "numbers.example",
                "nosource.example", "http.example", "date.example", "nodate.example"}) {
            assertFalse(r.restricted(FREELOOK, host), host);
        }
        assertFalse(warnings.isEmpty());
    }

    @Test void a_broken_file_or_another_schema_gives_an_empty_list_and_one_warning() {
        for (String json : new String[] {"", "{", "not json", "[]", "{\"schema\":2,\"servers\":[]}",
                "{\"schema\":1}", "{\"schema\":1,\"servers\":{}}", "{\"servers\":[]}"}) {
            warnings.clear();
            ServerRestrictions r = parse(json);
            assertEquals(0, r.serverCount(), json);
            assertEquals(1, warnings.size(), json + ": " + warnings);
        }
        warnings.clear();
        assertEquals(0, ServerRestrictions.parse(null, warnings::add).serverCount());
        assertEquals(1, warnings.size());
    }

    @Test void too_long_and_too_many_values_are_cut_at_fixed_limits() {
        StringBuilder big = new StringBuilder();
        while (big.length() <= ServerRestrictions.MAX_BYTES) big.append(' ');
        warnings.clear();
        assertEquals(0, parse(list(entry("\"example.net\"", "\"freelook\"")) + big).serverCount(), "file too large");
        assertEquals(1, warnings.size());

        List<String> entries = new ArrayList<String>();
        for (int i = 0; i < ServerRestrictions.MAX_SERVERS + 5; i++) entries.add(entry("\"s" + i + ".example\"", "\"reach\""));
        warnings.clear();
        ServerRestrictions many = parse(list(entries.toArray(new String[0])));
        assertEquals(ServerRestrictions.MAX_SERVERS, many.serverCount());
        assertFalse(many.restricted(REACH, "s" + ServerRestrictions.MAX_SERVERS + ".example"));
        assertFalse(warnings.isEmpty());

        StringBuilder hosts = new StringBuilder();
        for (int i = 0; i < ServerRestrictions.MAX_HOSTS + 1; i++) hosts.append(i == 0 ? "" : ",").append("\"h" + i + ".example\"");
        ServerRestrictions wide = parse(list(entry(hosts.toString(), "\"reach\"")));
        assertTrue(wide.restricted(REACH, "h0.example"));
        assertFalse(wide.restricted(REACH, "h" + ServerRestrictions.MAX_HOSTS + ".example"), "hosts after the limit");

        StringBuilder ids = new StringBuilder();
        for (int i = 0; i < ServerRestrictions.MAX_DENY; i++) ids.append("\"x").append(i).append("\",");
        ids.append("\"reach\"");
        warnings.clear();
        ServerRestrictions longDeny = parse(list(entry("\"d.example\"", ids.toString())));
        assertFalse(longDeny.restricted(REACH, "d.example"), "ids after the limit are dropped");
        assertTrue(warnings.size() <= ServerRestrictions.MAX_WARNINGS + 1, "warnings are capped: " + warnings.size());

        StringBuilder longId = new StringBuilder();
        for (int i = 0; i < 10_000; i++) longId.append('x');
        warnings.clear();
        parse(list(entry("\"e.example\"", "\"" + longId + "\"")));
        for (String w : warnings) {
            assertTrue(w.length() < 300, "a warning quotes at most a short prefix: " + w.length());
        }
        StringBuilder longSource = new StringBuilder("https://example.net/");
        for (int i = 0; i < 400; i++) longSource.append('a');
        ServerRestrictions src = parse(list("{\"hosts\":[\"s.example\"],\"deny\":[\"reach\"],\"source\":\""
                + longSource + "\",\"checked\":\"2026-12-06\"}"));
        assertFalse(src.restricted(REACH, "s.example"), "source longer than the limit");
    }

    @Test void warnings_never_carry_control_characters_or_unquoted_input() {
        parse(list(entry("\"example.net\"", "\"a\\u0000b\\nc%s%n\"")));
        assertEquals(1, warnings.size());
        String w = warnings.get(0);
        for (int i = 0; i < w.length(); i++) {
            assertTrue(w.charAt(i) >= 0x20 && w.charAt(i) < 0x7F, "printable ASCII only: " + w);
        }
    }

    @Test void a_server_address_that_is_no_host_matches_nothing() {
        ServerRestrictions r = parse(list(entry("\"example.net\"", "\"freelook\"")));
        assertFalse(r.restricted(FREELOOK, ""));
        assertFalse(r.restricted(FREELOOK, "example.net/../"));
        StringBuilder huge = new StringBuilder("a.");
        for (int i = 0; i < 100_000; i++) huge.append('a');
        assertFalse(r.restricted(FREELOOK, huge + ".example.net"));
    }

    @Test void the_lookup_of_the_same_server_is_cached_and_a_new_server_is_looked_up_fresh() {
        ServerRestrictions r = parse(list(entry("\"example.net\"", "\"freelook\"")));
        assertTrue(r.restricted(FREELOOK, "mc.example.net"));
        assertFalse(r.restricted(FREELOOK, "other.org"), "the cache never carries a lock to another server");
        assertTrue(r.restricted(FREELOOK, "mc.example.net"));
        assertFalse(r.restricted(FREELOOK, null));
    }

    @Test void the_lockable_list_covers_spec_9_1_and_the_m3_features_and_names_real_features() {
        for (String id : new String[] {"freelook", "minimap", "waypoints", "reach", "hitboxes", "combo", "cooldowns",
                "hit_color", "old_animations", "toggle_sprint"}) {
            assertTrue(Lockable.is(id), id);
        }
        for (String id : new String[] {"fps", "cps", "keystrokes", "coordinates", "zoom", "static_fov", "crosshair",
                "scoreboard", "", "FREELOOK"}) {
            assertFalse(Lockable.is(id), id);
        }
        Set<String> catalog = new HashSet<String>();
        for (Feature f : FeatureCatalog.create()) catalog.add(f.id());
        for (String id : Lockable.ids()) {
            if (!id.equals("minimap") && !id.equals("waypoints")) { // 44 and 45 come later
                assertTrue(catalog.contains(id), "lockable id names a feature: " + id);
            }
        }
    }

    @Test void the_shipped_list_loads_without_warnings_and_every_entry_names_its_source() throws Exception {
        ServerRestrictions shipped = ServerRestrictions.loadShipped(warnings::add);
        assertTrue(warnings.isEmpty(), warnings.toString());
        assertTrue(shipped.serverCount() >= 2, "Hypixel and MCC Island at least");
        assertTrue(shipped.restricted(FREELOOK, "mc.hypixel.net"));
        assertTrue(shipped.restricted(REACH, "mc.hypixel.net"));
        assertTrue(shipped.restricted(FREELOOK, "play.mccisland.net"));
        assertFalse(shipped.restricted(REACH, "play.mccisland.net"), "MCC Island allows reach indicators");
        assertFalse(shipped.restricted(FREELOOK, "localhost"));

        InputStream in = ServerRestrictions.class.getResourceAsStream(ServerRestrictions.RESOURCE);
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] buf = new byte[4096];
        for (int n; (n = in.read(buf)) > 0; ) out.write(buf, 0, n);
        in.close();
        Map<String, Object> root = JsonObjects.object(Json.parse(new String(out.toByteArray(), StandardCharsets.UTF_8)));
        for (Object o : (List<?>) root.get("servers")) {
            Map<String, Object> e = JsonObjects.object(o);
            assertTrue(JsonObjects.string(e, "source", "").startsWith("https://"), String.valueOf(e));
            LocalDate checked = LocalDate.parse(JsonObjects.string(e, "checked", ""));
            assertFalse(checked.isAfter(LocalDate.of(2026, 12, 6)), "checked lies in the past");
        }
    }
}
