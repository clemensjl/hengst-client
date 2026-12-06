package io.github.clemensjl.hengst.mod.common.map;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.util.ArrayList;
import java.util.List;
import org.junit.jupiter.api.Test;

/** M8: a waypoint file is foreign input when read: bounded in size, count and field lengths, broken means broken. */
class WaypointCodecTest {
    static String entry(String name, long x, long y, long z, String dim) {
        return "{\"name\":\"" + name + "\",\"x\":" + x + ",\"y\":" + y + ",\"z\":" + z + ",\"dim\":\"" + dim
                + "\",\"visible\":true}";
    }

    static String file(String... entries) {
        return "{\"schema\":1,\"points\":[" + String.join(",", entries) + "]}";
    }

    @Test void a_list_survives_a_round_trip() throws Exception {
        List<Waypoint> in = new ArrayList<Waypoint>();
        in.add(new Waypoint("Home", 10, 64, -20, "minecraft:overworld", true));
        in.add(new Waypoint("Fortress", -300, 70, 4000, "minecraft:the_nether", false));
        List<Waypoint> out = WaypointCodec.parse(WaypointCodec.write(in));
        assertEquals(2, out.size());
        assertEquals("Home", out.get(0).name());
        assertEquals(-20, out.get(0).z());
        assertEquals("minecraft:the_nether", out.get(1).dimension());
        assertFalse(out.get(1).visible());
    }

    @Test void names_are_cleaned_and_cut() throws Exception {
        List<Waypoint> out = WaypointCodec.parse(file(entry("§kE\\u0000vil\\u202e" + "x".repeat(100), 0, 0, 0, "overworld"),
                entry("   ", 0, 0, 0, "overworld")));
        assertEquals("Evil" + "x".repeat(WaypointCodec.MAX_NAME - 4), out.get(0).name());
        assertEquals(WaypointCodec.MAX_NAME, out.get(0).name().length());
        assertEquals("Waypoint", out.get(1).name(), "an empty name gets a plain one");
    }

    @Test void entries_out_of_range_or_with_odd_fields_are_dropped() throws Exception {
        List<Waypoint> out = WaypointCodec.parse(file(
                entry("ok", 1, 2, 3, "minecraft:overworld"),
                entry("far", 30_000_001, 0, 0, "overworld"),
                entry("deep", 0, -2049, 0, "overworld"),
                entry("dim", 0, 0, 0, "../../x"),
                entry("dim2", 0, 0, 0, "x".repeat(65)),
                "{\"name\":\"no coords\"}",
                "\"just text\""));
        assertEquals(1, out.size());
        assertEquals("ok", out.get(0).name());
    }

    @Test void a_broken_file_is_refused_as_a_whole() {
        for (String bad : new String[] {"", "not json", "[]", "{\"schema\":2,\"points\":[]}",
                "{\"schema\":1,\"points\":{}}", "{\"schema\":1}", "{\"schema\":1,\"points\":[" }) {
            assertThrows(WaypointCodec.BrokenFile.class, () -> WaypointCodec.parse(bad), bad);
        }
        StringBuilder many = new StringBuilder("{\"schema\":1,\"points\":[");
        for (int i = 0; i <= WaypointCodec.MAX_POINTS; i++) {
            many.append(i == 0 ? "" : ",").append(entry("p" + i, i, 0, 0, "overworld"));
        }
        assertThrows(WaypointCodec.BrokenFile.class, () -> WaypointCodec.parse(many.append("]}").toString()),
                "more than " + WaypointCodec.MAX_POINTS + " points");
        assertThrows(WaypointCodec.BrokenFile.class,
                () -> WaypointCodec.parse("{\"schema\":1,\"points\":[],\"pad\":\"" + "x".repeat(WaypointCodec.MAX_BYTES) + "\"}"),
                "larger than the limit");
    }

    @Test void a_dimension_is_kept_only_in_a_narrow_character_set() {
        assertEquals("minecraft:overworld", WaypointCodec.dimension("minecraft:overworld"));
        assertEquals("overworld", WaypointCodec.dimension("overworld"));
        assertEquals("unknown", WaypointCodec.dimension(null));
        assertEquals("unknown", WaypointCodec.dimension("../x"));
        assertEquals("unknown", WaypointCodec.dimension("Evil‮Dim"));
        assertTrue(WaypointCodec.dimension("mod:sub/dim_1-a.b").length() > 0);
    }
}
