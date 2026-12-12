package io.github.clemensjl.hengst.mod.common.map;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.files.IoWorker;
import io.github.clemensjl.hengst.mod.common.files.SafeFiles;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Instant;
import java.time.ZoneOffset;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.stream.Collectors;
import java.util.stream.Stream;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** M8: waypoint files live only under hengst/waypoints with hashed names, are written atomically, never deleted. */
class WaypointStoreTest {
    @TempDir Path config;
    final Clock clock = Clock.fixed(Instant.parse("2026-12-06T10:15:30Z"), ZoneOffset.UTC);
    WaypointStore store;

    @BeforeEach void setUp() {
        store = new WaypointStore(config, IoWorker.direct(), clock);
    }

    Path dir() {
        return config.resolve("hengst").resolve("waypoints");
    }

    List<String> files() throws Exception {
        try (Stream<Path> s = Files.list(dir())) {
            return s.map(p -> p.getFileName().toString()).sorted().collect(Collectors.toList());
        }
    }

    WaypointStore.Loaded load(String key) {
        store.load(key);
        WaypointStore.Loaded r = store.poll();
        assertNotNull(r);
        assertNull(store.poll());
        return r;
    }

    @Test void a_missing_file_is_an_empty_writable_list() {
        WaypointStore.Loaded r = load("server\u0000mc.example.net");
        assertTrue(r.points().isEmpty());
        assertFalse(r.readOnly());
        assertEquals("server\u0000mc.example.net", r.key());
    }

    @Test void a_saved_list_comes_back_from_a_hashed_file_name() throws Exception {
        String key = "server\u0000mc.example.net";
        List<Waypoint> pts = new ArrayList<Waypoint>();
        pts.add(new Waypoint("Base", 1, 2, 3, "minecraft:overworld", true));
        store.save(key, WaypointCodec.write(pts));
        assertEquals(Collections.singletonList(SafeFiles.hashedName("waypoints", key)), files());
        assertFalse(files().get(0).contains("example"), "the host is never part of a file name");
        assertEquals("Base", load(key).points().get(0).name());
        assertTrue(load("server\u0000other.net").points().isEmpty(), "every server has its own file");
    }

    @Test void hostile_keys_stay_in_the_folder() throws Exception {
        for (String key : new String[] {"server\u0000../../evil", "world\u0000C:\\Windows", "world\u0000CON",
                "world\u0000\\\\srv\\share", "world\u0000name. "}) {
            store.save(key, WaypointCodec.write(Collections.<Waypoint>emptyList()));
        }
        assertEquals(5, files().size());
        try (Stream<Path> s = Files.list(config)) {
            assertEquals(Collections.singletonList("hengst"),
                    s.map(p -> p.getFileName().toString()).collect(Collectors.toList()));
        }
    }

    @Test void a_broken_file_is_moved_aside_and_the_list_starts_empty() throws Exception {
        String key = "world\u0000My World";
        Files.createDirectories(dir());
        Path file = dir().resolve(SafeFiles.hashedName("waypoints", key));
        Files.write(file, "{ not json".getBytes(StandardCharsets.UTF_8));
        WaypointStore.Loaded r = load(key);
        assertTrue(r.points().isEmpty());
        assertFalse(r.readOnly());
        assertTrue(r.warning() != null && r.warning().contains("broken"), String.valueOf(r.warning()));
        assertEquals(1, files().size(), "the original was moved, not copied");
        assertTrue(files().get(0).contains(".broken-20261206-101530"), files().toString());
    }

    @Test void an_oversized_file_is_not_read_into_memory() throws Exception {
        String key = "world\u0000Big";
        Files.createDirectories(dir());
        Path file = dir().resolve(SafeFiles.hashedName("waypoints", key));
        Files.write(file, new byte[WaypointCodec.MAX_BYTES + 1]);
        assertTrue(load(key).points().isEmpty());
        assertTrue(files().get(0).contains(".broken-"));
    }

    @Test void an_unreadable_file_makes_the_list_read_only_and_is_never_overwritten() throws Exception {
        String key = "world\u0000Locked";
        Path file = dir().resolve(SafeFiles.hashedName("waypoints", key));
        Files.createDirectories(file); // a folder where the file should be: cannot be read as a file
        Files.write(file.resolve("keep.txt"), "mine".getBytes(StandardCharsets.UTF_8));
        WaypointStore.Loaded r = load(key);
        assertTrue(r.readOnly());
        assertTrue(Files.isDirectory(file));
        assertEquals("mine", new String(Files.readAllBytes(file.resolve("keep.txt")), StandardCharsets.UTF_8),
                "nothing the mod did not create is touched");
    }

    @Test void other_files_in_the_folder_are_left_alone() throws Exception {
        Files.createDirectories(dir());
        Files.write(dir().resolve("notes.txt"), "x".getBytes(StandardCharsets.UTF_8));
        store.save("world\u0000A", WaypointCodec.write(Collections.<Waypoint>emptyList()));
        assertTrue(files().contains("notes.txt"));
    }
}
