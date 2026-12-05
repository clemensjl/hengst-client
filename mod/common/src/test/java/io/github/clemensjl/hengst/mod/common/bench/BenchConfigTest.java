package io.github.clemensjl.hengst.mod.common.bench;

import static java.nio.charset.StandardCharsets.UTF_8;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class BenchConfigTest {
    @TempDir Path dir;
    final List<String> log = new ArrayList<>();

    private String write(String json) throws Exception {
        Path f = dir.resolve("bench.json");
        Files.write(f, json.getBytes(UTF_8));
        return f.toString();
    }

    @Test void the_property_name_is_hengst_bench() {
        assertEquals("hengst.bench", BenchConfig.PROPERTY);
    }

    @Test void minimal_file_gets_the_defaults() throws Exception {
        BenchConfig c = BenchConfig.load(
                write("{\"world\":\"hengst-bench\",\"seed\":-42,\"resultFile\":\"result.json\"}"), log::add);
        assertNotNull(c, log.toString());
        assertEquals("hengst-bench", c.world());
        assertEquals(-42L, c.seed());
        assertEquals(30, c.warmupSeconds());
        assertEquals(60, c.measureSeconds());
        assertEquals(6.0, c.degreesPerSecond(), 0.0);
        assertEquals(0.0, c.pitch(), 0.0);
        assertFalse(c.firstRun());
        assertEquals(dir.resolve("result.json").toAbsolutePath().normalize(), c.resultFile());
        assertTrue(log.isEmpty(), log.toString());
    }

    @Test void every_field_is_read() throws Exception {
        BenchConfig c = BenchConfig.load(write("{\"schema\":1,\"world\":\"w_1\",\"seed\":7,\"warmupSeconds\":2,"
                + "\"measureSeconds\":3,\"degreesPerSecond\":-12.5,\"pitch\":15,\"resultFile\":\"out/r.json\","
                + "\"firstRun\":true}"), log::add);
        assertNotNull(c, log.toString());
        assertEquals(2, c.warmupSeconds());
        assertEquals(3, c.measureSeconds());
        assertEquals(-12.5, c.degreesPerSecond(), 0.0);
        assertEquals(15.0, c.pitch(), 0.0);
        assertTrue(c.firstRun());
        assertEquals(dir.resolve("out").resolve("r.json").toAbsolutePath().normalize(), c.resultFile());
    }

    /** Each broken file is refused with exactly one log line that names the problem, never with an exception. */
    @Test void bad_config_is_refused_with_a_log_line() throws Exception {
        String[][] cases = {
            {"not json", "{"},
            {"not an object", "[]"},
            {"newer schema", "{\"schema\":2,\"world\":\"w\",\"seed\":1,\"resultFile\":\"r.json\"}"},
            {"missing world", "{\"seed\":1,\"resultFile\":\"r.json\"}"},
            {"bad world name", "{\"world\":\"../w\",\"seed\":1,\"resultFile\":\"r.json\"}"},
            {"long world name", "{\"world\":\"" + "w".repeat(33) + "\",\"seed\":1,\"resultFile\":\"r.json\"}"},
            {"missing seed", "{\"world\":\"w\",\"resultFile\":\"r.json\"}"},
            {"seed not an integer", "{\"world\":\"w\",\"seed\":1.5,\"resultFile\":\"r.json\"}"},
            {"missing result file", "{\"world\":\"w\",\"seed\":1}"},
            {"result file escapes", "{\"world\":\"w\",\"seed\":1,\"resultFile\":\"../r.json\"}"},
            {"result file absolute", "{\"world\":\"w\",\"seed\":1,\"resultFile\":\""
                    + dir.resolve("r.json").toAbsolutePath().toString().replace("\\", "\\\\") + "\"}"},
            {"measure too long", "{\"world\":\"w\",\"seed\":1,\"resultFile\":\"r.json\",\"measureSeconds\":601}"},
            {"measure zero", "{\"world\":\"w\",\"seed\":1,\"resultFile\":\"r.json\",\"measureSeconds\":0}"},
            {"warmup negative", "{\"world\":\"w\",\"seed\":1,\"resultFile\":\"r.json\",\"warmupSeconds\":-1}"},
            {"wrong type", "{\"world\":\"w\",\"seed\":1,\"resultFile\":\"r.json\",\"warmupSeconds\":\"30\"}"},
            {"turn too fast", "{\"world\":\"w\",\"seed\":1,\"resultFile\":\"r.json\",\"degreesPerSecond\":361}"},
            {"pitch out of range", "{\"world\":\"w\",\"seed\":1,\"resultFile\":\"r.json\",\"pitch\":91}"},
            {"first run not a boolean", "{\"world\":\"w\",\"seed\":1,\"resultFile\":\"r.json\",\"firstRun\":1}"},
        };
        for (String[] c : cases) {
            log.clear();
            assertNull(BenchConfig.load(write(c[1]), log::add), c[0]);
            assertEquals(1, log.size(), c[0] + ": " + log);
            assertTrue(log.get(0).startsWith("Hengst bench:"), log.get(0));
        }
    }

    @Test void missing_file_and_empty_property_are_refused_with_a_log_line() {
        assertNull(BenchConfig.load(dir.resolve("nope.json").toString(), log::add));
        assertNull(BenchConfig.load("", log::add));
        assertNull(BenchConfig.load(null, log::add));
        assertEquals(3, log.size(), log.toString());
    }

    @Test void the_constructor_checks_the_same_rules() {
        Path r = dir.resolve("r.json");
        assertThrows(IllegalArgumentException.class, () -> new BenchConfig("a b", 1, 30, 60, 6, 0, r, false));
        assertThrows(IllegalArgumentException.class, () -> new BenchConfig("w", 1, 30, 60, Double.NaN, 0, r, false));
        assertThrows(IllegalArgumentException.class, () -> new BenchConfig("w", 1, 30, 60, 6, 0, null, false));
        assertEquals("w", new BenchConfig("w", 1, 2, 3, 6, 0, r, false).world());
    }
}
