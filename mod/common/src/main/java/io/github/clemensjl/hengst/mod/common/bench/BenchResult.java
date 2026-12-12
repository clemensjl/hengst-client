package io.github.clemensjl.hengst.mod.common.bench;

import io.github.clemensjl.hengst.mod.common.config.AtomicFiles;
import io.github.clemensjl.hengst.mod.common.json.Json;
import java.io.IOException;
import java.lang.management.GarbageCollectorMXBean;
import java.lang.management.ManagementFactory;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * The result file of one run (the contract {@code hengst bench} reads), JSON, UTF-8, keys in this order:
 * {@code schema} (1), {@code valid} (true when {@code problems} is empty), {@code problems} (list of codes:
 * {@code unfocused}, {@code screenOpened}, {@code playerDead}, {@code worldLeft}, {@code worldNotLoaded},
 * {@code frameCapacity}, {@code noFrames}), {@code firstRun}, {@code world}, {@code seed}, {@code warmupSeconds},
 * {@code measureSeconds}, {@code degreesPerSecond}, {@code pitch}, {@code frames}, {@code durationMs},
 * {@code avgFps}, {@code onePercentLowFps}, {@code medianFrameMs}, {@code p99FrameMs}, {@code maxFrameMs},
 * {@code focusShare} (0 to 1), {@code gameVersion}, {@code javaVersion}, {@code gc} (names of the JVM's collectors),
 * {@code maxMemoryMb}, {@code modCount}, {@code renderer}, {@code hud} (the config's HUD case, echoed),
 * {@code measureStartMillis} and {@code measureEndMillis} (wall clock, milliseconds since the epoch, at the begin and
 * end of the measurement; both 0 if it never began). The last three were added in Phase 7 under schema 1 (additive).
 * The statistics are defined in {@link BenchStats}.
 */
public final class BenchResult {
    static final int SCHEMA = 1;

    private BenchResult() {}

    /** The environment written next to the numbers. */
    public static final class Environment {
        final String gameVersion;
        final String javaVersion;
        final List<String> gc;
        final long maxMemoryMb;
        final int modCount;
        final String renderer;

        Environment(String gameVersion, String javaVersion, List<String> gc, long maxMemoryMb, int modCount,
                String renderer) {
            this.gameVersion = gameVersion;
            this.javaVersion = javaVersion;
            this.gc = gc;
            this.maxMemoryMb = maxMemoryMb;
            this.modCount = modCount;
            this.renderer = renderer;
        }

        /** Reads this JVM and asks the game for renderer and mod count. Cold path. */
        static Environment capture(String gameVersion, BenchControl control) {
            List<String> gc = new ArrayList<String>();
            for (GarbageCollectorMXBean bean : ManagementFactory.getGarbageCollectorMXBeans()) {
                gc.add(bean.getName());
            }
            return new Environment(gameVersion, System.getProperty("java.version"), gc,
                    Runtime.getRuntime().maxMemory() / (1024 * 1024), control.loadedModCount(), control.glRenderer());
        }
    }

    static Map<String, Object> toJson(BenchConfig c, BenchStats s, List<String> problems, Environment env,
            long measureStartMillis, long measureEndMillis) {
        Map<String, Object> m = new LinkedHashMap<String, Object>();
        m.put("schema", (long) SCHEMA);
        m.put("valid", problems.isEmpty());
        m.put("problems", Collections.unmodifiableList(new ArrayList<Object>(problems)));
        m.put("firstRun", c.firstRun());
        m.put("world", c.world());
        m.put("seed", c.seed());
        m.put("warmupSeconds", (long) c.warmupSeconds());
        m.put("measureSeconds", (long) c.measureSeconds());
        m.put("degreesPerSecond", c.degreesPerSecond());
        m.put("pitch", c.pitch());
        m.put("frames", (long) s.frames);
        m.put("durationMs", s.durationMs);
        m.put("avgFps", s.avgFps);
        m.put("onePercentLowFps", s.onePercentLowFps);
        m.put("medianFrameMs", s.medianFrameMs);
        m.put("p99FrameMs", s.p99FrameMs);
        m.put("maxFrameMs", s.maxFrameMs);
        m.put("focusShare", s.focusShare);
        m.put("gameVersion", env.gameVersion);
        m.put("javaVersion", env.javaVersion);
        m.put("gc", new ArrayList<Object>(env.gc));
        m.put("maxMemoryMb", env.maxMemoryMb);
        m.put("modCount", (long) env.modCount);
        m.put("renderer", env.renderer);
        m.put("hud", c.hud().id());
        m.put("measureStartMillis", measureStartMillis);
        m.put("measureEndMillis", measureEndMillis);
        return m;
    }

    /** Creates the parent folder if needed and writes atomically (temporary file, then a move over the target). */
    static void write(Path file, Map<String, Object> json) throws IOException {
        Path parent = file.getParent();
        if (parent != null) {
            Files.createDirectories(parent);
        }
        AtomicFiles.writeUtf8(file, Json.write(json) + "\n");
    }
}
