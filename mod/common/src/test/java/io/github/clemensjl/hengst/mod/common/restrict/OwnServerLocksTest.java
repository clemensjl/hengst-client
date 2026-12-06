package io.github.clemensjl.hengst.mod.common.restrict;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.json.Json;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import org.junit.jupiter.api.Test;

/** Spec 9.2: the player's own off switch per server, in settings.json under the normalized host; only ever stricter. */
class OwnServerLocksTest {
    final List<String> warnings = new ArrayList<String>();

    OwnServerLocks read(String json) throws Exception {
        return OwnServerLocks.fromJson(Json.parse(json), warnings::add);
    }

    @Test void a_lock_is_kept_per_normalized_host_and_found_from_the_raw_address() throws Exception {
        OwnServerLocks locks = read("{\"mc.example.net\":[\"freelook\",\"reach\"]}");
        assertTrue(locks.locked("mc.example.net", "freelook"));
        assertTrue(locks.restricted(ServerRestrictionsTest.FREELOOK, "MC.example.net:25565"));
        assertTrue(locks.restricted(ServerRestrictionsTest.REACH, "mc.example.net."));
        assertFalse(locks.restricted(ServerRestrictionsTest.FREELOOK, "example.net"), "no subdomain rule for own locks");
        assertFalse(locks.restricted(ServerRestrictionsTest.FREELOOK, "play.mc.example.net"));
        assertFalse(locks.restricted(ServerRestrictionsTest.FREELOOK, null));
        assertFalse(locks.restricted(ServerRestrictionsTest.HITBOXES, "mc.example.net"));
        assertTrue(warnings.isEmpty(), warnings.toString());
    }

    @Test void foreign_ids_bad_hosts_and_wrong_types_are_dropped_with_a_warning() throws Exception {
        OwnServerLocks locks = read("{\"mc.example.net\":[\"fps\",\"freelook\",\"freelook\",3,null],"
                + "\"Upper.Example\":[\"reach\"],\"x.example:25565\":[\"reach\"],\"bad/..\":[\"reach\"],"
                + "\"list.example\":\"reach\",\"empty.example\":[]}");
        assertTrue(locks.locked("mc.example.net", "freelook"));
        assertFalse(locks.locked("mc.example.net", "fps"));
        assertEquals(1, locks.ids("mc.example.net").size(), "the duplicate counts once");
        assertFalse(locks.restricted(ServerRestrictionsTest.REACH, "upper.example"));
        assertFalse(locks.restricted(ServerRestrictionsTest.REACH, "x.example"));
        assertFalse(locks.restricted(ServerRestrictionsTest.REACH, "list.example"));
        assertEquals(Arrays.asList("mc.example.net"), new ArrayList<String>(locks.hosts()));
        assertFalse(warnings.isEmpty());
    }

    @Test void anything_but_an_object_gives_no_locks() throws Exception {
        for (String json : new String[] {"[]", "\"x\"", "3", "null", "true"}) {
            warnings.clear();
            assertTrue(read(json).hosts().isEmpty(), json);
        }
        assertTrue(OwnServerLocks.fromJson(null, warnings::add).hosts().isEmpty(), "a missing key is no problem");
    }

    @Test void at_most_max_hosts_are_read_and_set() throws Exception {
        Map<String, Object> m = new LinkedHashMap<String, Object>();
        for (int i = 0; i < OwnServerLocks.MAX_HOSTS + 10; i++) m.put("h" + i + ".example", Arrays.asList("reach"));
        OwnServerLocks locks = OwnServerLocks.fromJson(m, warnings::add);
        assertEquals(OwnServerLocks.MAX_HOSTS, locks.hosts().size());
        assertFalse(warnings.isEmpty());
        assertFalse(locks.set("new.example", "reach", true), "full: a new host is refused");
        assertTrue(locks.set("h0.example", "freelook", true), "a known host still takes more locks");
    }

    @Test void set_accepts_only_normalized_hosts_and_lockable_ids_and_writes_back_sorted() {
        OwnServerLocks locks = OwnServerLocks.fromJson(null, warnings::add);
        assertTrue(locks.set("mc.example.net", "reach", true));
        assertTrue(locks.set("mc.example.net", "freelook", true));
        assertFalse(locks.set("mc.example.net", "freelook", true), "no change");
        assertThrows(IllegalArgumentException.class, () -> locks.set("MC.example.net", "reach", true));
        assertThrows(IllegalArgumentException.class, () -> locks.set("mc.example.net:1", "reach", true));
        assertThrows(IllegalArgumentException.class, () -> locks.set(null, "reach", true));
        assertThrows(IllegalArgumentException.class, () -> locks.set("mc.example.net", "fps", true));
        assertEquals("{\"mc.example.net\":[\"freelook\",\"reach\"]}", Json.write(locks.toJson()).replaceAll("\\s", ""));
        assertTrue(locks.set("mc.example.net", "freelook", false));
        assertTrue(locks.set("mc.example.net", "reach", false));
        assertTrue(locks.hosts().isEmpty(), "a host without locks is dropped");
        assertEquals("{}", Json.write(locks.toJson()).replaceAll("\\s", ""));
    }
}
