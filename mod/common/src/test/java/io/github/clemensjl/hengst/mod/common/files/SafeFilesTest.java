package io.github.clemensjl.hengst.mod.common.files;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;
import static org.junit.jupiter.api.Assumptions.assumeTrue;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** M8: file names from foreign text (server, world, dimension) are only ever a hash, and paths stay in their folder. */
class SafeFilesTest {
    @TempDir Path dir;

    static final String[] HOSTILE = {"", "..", "../../evil", "a/b", "a\\b", "C:\\Windows\\x", "C:x", "\\\\server\\share",
        "//server/share", "CON", "con", "NUL.json", "com1", "LPT9.txt", "name.", "name ", " name", ".hidden",
        "\u0000", "\u202eevil", "a:b", "aux.json.", "x".repeat(300), "\u00e4\u00f6\u00fc", "*?<>|\""};

    @Test void a_hashed_name_is_32_hex_characters_and_never_contains_the_key() {
        for (String key : HOSTILE) {
            String n = SafeFiles.hashedName("waypoints", key);
            assertTrue(n.matches("[0-9a-f]{32}\\.json"), n);
            assertTrue(SafeFiles.safeName(n), n);
        }
        assertEquals(SafeFiles.hashedName("waypoints", "server\u0000mc.example.net"),
                SafeFiles.hashedName("waypoints", "server\u0000mc.example.net"), "stable");
        assertNotEquals(SafeFiles.hashedName("waypoints", "server\u0000a"), SafeFiles.hashedName("waypoints", "world\u0000a"));
        assertNotEquals(SafeFiles.hashedName("waypoints", "a"), SafeFiles.hashedName("other", "a"));
        assertFalse(SafeFiles.hashedName("waypoints", "example").contains("example"));
    }

    @Test void unsafe_names_are_refused() {
        for (String n : HOSTILE) {
            assertFalse(SafeFiles.safeName(n), n);
        }
        assertFalse(SafeFiles.safeName(null));
        assertFalse(SafeFiles.safeName("a..b.json"));
        assertFalse(SafeFiles.safeName("x".repeat(65)));
        assertTrue(SafeFiles.safeName("0123456789abcdef0123456789abcdef.json"));
        assertTrue(SafeFiles.safeName("2026-12-06_10.15.30.png"), "a screenshot name of the game");
    }

    @Test void a_path_stays_inside_its_folder() throws IOException {
        Path p = SafeFiles.inside(dir, "abc.json");
        assertEquals(dir.toAbsolutePath().normalize(), p.getParent());
        for (String n : HOSTILE) {
            assertThrows(IOException.class, () -> SafeFiles.inside(dir, n), n);
        }
    }

    @Test void a_link_is_never_followed() throws IOException {
        Path target = Files.createDirectory(dir.resolve("elsewhere"));
        Path link = dir.resolve("abc.json");
        try {
            Files.createSymbolicLink(link, target.resolve("x.json"));
        } catch (IOException | UnsupportedOperationException | SecurityException e) {
            assumeTrue(false, "symbolic links need a privilege here");
        }
        assertThrows(IOException.class, () -> SafeFiles.inside(dir, "abc.json"));
    }

    @Test void the_folder_is_created_below_the_base_and_never_through_a_link() throws IOException {
        Path made = SafeFiles.folder(dir, "hengst", "waypoints");
        assertTrue(Files.isDirectory(made));
        assertEquals(dir.resolve("hengst").resolve("waypoints").toAbsolutePath().normalize(), made);
        assertThrows(IOException.class, () -> SafeFiles.folder(dir, "..", "x"));
    }
}
