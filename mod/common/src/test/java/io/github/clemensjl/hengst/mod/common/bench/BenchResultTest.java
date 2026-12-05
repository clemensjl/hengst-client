package io.github.clemensjl.hengst.mod.common.bench;

import static java.nio.charset.StandardCharsets.UTF_8;
import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.json.Json;
import io.github.clemensjl.hengst.mod.common.json.JsonObjects;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;
import java.util.stream.Stream;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class BenchResultTest {
    private static final long MS = 1_000_000L;
    @TempDir Path dir;

    private static BenchResult.Environment env() {
        return new BenchResult.Environment("26.3", "25.0.1", Arrays.asList("G1 Young Generation", "G1 Old Generation"),
                4096, 12, "NVIDIA GeForce RTX 4070 SUPER");
    }

    private Map<String, Object> json(List<String> problems) {
        BenchConfig c = new BenchConfig("w", 3L, 30, 60, 6.0, 0.0, dir.resolve("r.json"), true,
                BenchConfig.Hud.DEFAULT, 300);
        long[] f = new long[] {10 * MS, 20 * MS};
        return BenchResult.toJson(c, BenchStats.of(f, 2, 30 * MS), problems, env(), 1_765_000_000_000L,
                1_765_000_060_000L);
    }

    private List<String> files() throws IOException {
        try (Stream<Path> s = Files.list(dir)) {
            return s.map(p -> p.getFileName().toString()).sorted().collect(Collectors.toList());
        }
    }

    @Test void the_result_names_every_field_of_the_contract_in_order() {
        Map<String, Object> m = json(Collections.<String>emptyList());
        assertEquals(Arrays.asList("schema", "valid", "problems", "firstRun", "world", "seed", "warmupSeconds",
                "measureSeconds", "degreesPerSecond", "pitch", "frames", "durationMs", "avgFps", "onePercentLowFps",
                "medianFrameMs", "p99FrameMs", "maxFrameMs", "focusShare", "gameVersion", "javaVersion", "gc",
                "maxMemoryMb", "modCount", "renderer", "hud", "measureStartMillis", "measureEndMillis"),
                new ArrayList<>(m.keySet()));
        assertEquals(1L, m.get("schema"));
        assertEquals("default", m.get("hud"));
        assertEquals(1_765_000_000_000L, m.get("measureStartMillis"));
        assertEquals(1_765_000_060_000L, m.get("measureEndMillis"));
        assertEquals(Boolean.TRUE, m.get("valid"));
        assertEquals(Boolean.TRUE, m.get("firstRun"));
        assertEquals(2, ((Number) m.get("frames")).intValue());
        assertEquals(15.0, (Double) m.get("medianFrameMs"), 1e-9);
        assertEquals(Arrays.asList("G1 Young Generation", "G1 Old Generation"), m.get("gc"));
    }

    @Test void a_problem_makes_the_result_invalid() {
        Map<String, Object> m = json(Collections.singletonList("unfocused"));
        assertEquals(Boolean.FALSE, m.get("valid"));
        assertEquals(Collections.singletonList("unfocused"), m.get("problems"));
    }

    @Test void result_is_written_atomically() throws Exception {
        Path target = dir.resolve("r.json");
        Files.write(target, "old".getBytes(UTF_8));
        BenchResult.write(target, json(Collections.<String>emptyList()));
        Map<String, Object> back = JsonObjects.object(Json.parse(new String(Files.readAllBytes(target), UTF_8)));
        assertEquals("w", back.get("world"));
        assertEquals(Collections.singletonList("r.json"), files(), "replaced in place, no temporary file left");

        // A target that cannot be replaced: the write fails as a whole, the old entry stays, nothing is left over.
        Path blocked = dir.resolve("blocked.json");
        Files.createDirectories(blocked);
        Files.write(blocked.resolve("keep"), new byte[] {7});
        assertThrows(IOException.class, () -> BenchResult.write(blocked, json(Collections.<String>emptyList())));
        assertTrue(Files.isDirectory(blocked));
        assertArrayEquals(new byte[] {7}, Files.readAllBytes(blocked.resolve("keep")));
        assertEquals(Arrays.asList("blocked.json", "r.json"), files());
    }

    @Test void a_missing_parent_folder_is_created() throws Exception {
        Path target = dir.resolve("a").resolve("b").resolve("r.json");
        BenchResult.write(target, json(Collections.<String>emptyList()));
        assertTrue(Files.isRegularFile(target));
        assertFalse(Files.exists(target.resolveSibling("r.json.tmp")));
    }

    @Test void the_environment_of_this_jvm_is_read() {
        BenchResult.Environment e = BenchResult.Environment.capture("1.8.9", new FakeBenchControl());
        assertEquals("1.8.9", e.gameVersion);
        assertEquals(System.getProperty("java.version"), e.javaVersion);
        assertFalse(e.gc.isEmpty());
        assertEquals(Runtime.getRuntime().maxMemory() / (1024 * 1024), e.maxMemoryMb);
        assertEquals(3, e.modCount);
        assertEquals("Test GPU/PCIe/SSE2", e.renderer);
    }
}
