package io.github.clemensjl.hengst.mod.common.bench;

import io.github.clemensjl.hengst.mod.common.json.Json;
import io.github.clemensjl.hengst.mod.common.json.JsonException;
import io.github.clemensjl.hengst.mod.common.json.JsonObjects;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.Map;
import java.util.function.Consumer;
import java.util.regex.Pattern;

/**
 * The settings of one measuring run, read from the JSON file named by the system property {@value #PROPERTY}
 * (written by {@code hengst bench}). Fields: {@code world} (folder name, {@code [A-Za-z0-9_-]}, 1 to 32 characters),
 * {@code seed} (integer), {@code resultFile} (relative path below the folder of this file), and optional
 * {@code schema} (1), {@code warmupSeconds} (0 to 600, default 30), {@code measureSeconds} (1 to 600, default 60),
 * {@code degreesPerSecond} (-360 to 360, default 6: one turn a minute), {@code pitch} (-90 to 90, default 0),
 * {@code firstRun} (default false; copied into the result, the run is otherwise the same), {@code hud}
 * ({@code "off"}, {@code "default"} or {@code "all"}, default off; see {@link Hud}), {@code focusWaitSeconds} (0 to
 * 1800, default 300: how long the run waits for the window focus before the warm-up).
 */
public final class BenchConfig {
    /** The system property that switches the measuring mode on; its value is the path of the config file. */
    public static final String PROPERTY = "hengst.bench";

    /**
     * The HUD a run draws, from a profile built only in memory (the player's profile is neither read nor written):
     * nothing, the four modules that are on at first start at their default places, or every HUD module the version
     * supports at its default place.
     */
    public enum Hud {
        OFF("off"), DEFAULT("default"), ALL("all");

        private final String id;

        Hud(String id) {
            this.id = id;
        }

        /** The value in the config and the result file. */
        public String id() {
            return id;
        }

        static Hud parse(String id) {
            for (Hud h : values()) {
                if (h.id.equals(id)) {
                    return h;
                }
            }
            return null;
        }
    }

    static final int SCHEMA = 1;
    private static final int MAX_FILE_BYTES = 64 * 1024;
    private static final int DEFAULT_FOCUS_WAIT_SECONDS = 300;
    private static final Pattern WORLD = Pattern.compile("[A-Za-z0-9_-]{1,32}");

    private final String world;
    private final long seed;
    private final int warmupSeconds;
    private final int measureSeconds;
    private final double degreesPerSecond;
    private final double pitch;
    private final Path resultFile;
    private final boolean firstRun;
    private final Hud hud;
    private final int focusWaitSeconds;

    /** As the full constructor with the HUD off and a focus wait of 300 s (the Phase 6 behaviour). */
    public BenchConfig(String world, long seed, int warmupSeconds, int measureSeconds, double degreesPerSecond,
            double pitch, Path resultFile, boolean firstRun) {
        this(world, seed, warmupSeconds, measureSeconds, degreesPerSecond, pitch, resultFile, firstRun, Hud.OFF,
                DEFAULT_FOCUS_WAIT_SECONDS);
    }

    /** Checks every value; {@link IllegalArgumentException} names the first that is out of range. */
    public BenchConfig(String world, long seed, int warmupSeconds, int measureSeconds, double degreesPerSecond,
            double pitch, Path resultFile, boolean firstRun, Hud hud, int focusWaitSeconds) {
        if (world == null || !WORLD.matcher(world).matches()) {
            throw new IllegalArgumentException("world must be 1 to 32 characters of A-Z, a-z, 0-9, _ and -");
        }
        if (warmupSeconds < 0 || warmupSeconds > 600) {
            throw new IllegalArgumentException("warmupSeconds must be 0 to 600");
        }
        if (measureSeconds < 1 || measureSeconds > 600) {
            throw new IllegalArgumentException("measureSeconds must be 1 to 600");
        }
        if (!(degreesPerSecond >= -360 && degreesPerSecond <= 360)) {
            throw new IllegalArgumentException("degreesPerSecond must be -360 to 360");
        }
        if (!(pitch >= -90 && pitch <= 90)) {
            throw new IllegalArgumentException("pitch must be -90 to 90");
        }
        if (resultFile == null) {
            throw new IllegalArgumentException("resultFile is missing");
        }
        if (hud == null) {
            throw new IllegalArgumentException("hud is missing");
        }
        if (focusWaitSeconds < 0 || focusWaitSeconds > 1800) {
            throw new IllegalArgumentException("focusWaitSeconds must be 0 to 1800");
        }
        this.hud = hud;
        this.focusWaitSeconds = focusWaitSeconds;
        this.world = world;
        this.seed = seed;
        this.warmupSeconds = warmupSeconds;
        this.measureSeconds = measureSeconds;
        this.degreesPerSecond = degreesPerSecond;
        this.pitch = pitch;
        this.resultFile = resultFile;
        this.firstRun = firstRun;
    }

    /**
     * Reads the file named by the property value. Null, after exactly one log line starting with "Hengst bench:", if
     * the value is empty or the file is missing, unreadable, larger than 64 KB, not valid JSON, from a newer schema or
     * has a missing, mistyped or out-of-range field. Never throws for bad input.
     */
    public static BenchConfig load(String propertyValue, Consumer<String> log) {
        if (propertyValue == null || propertyValue.isEmpty()) {
            log.accept("Hengst bench: -D" + PROPERTY + " names no config file; measuring mode off");
            return null;
        }
        try {
            Path file = Paths.get(propertyValue).toAbsolutePath().normalize();
            if (Files.size(file) > MAX_FILE_BYTES) {
                throw new IllegalArgumentException("larger than " + MAX_FILE_BYTES + " bytes");
            }
            byte[] bytes = Files.readAllBytes(file);
            String text = StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes)).toString();
            Object parsed = Json.parse(text);
            if (!(parsed instanceof Map)) {
                throw new IllegalArgumentException("not a JSON object");
            }
            return fromJson(JsonObjects.object(parsed), file.getParent());
        } catch (IOException | JsonException | IllegalArgumentException e) {
            // IllegalArgumentException includes InvalidPathException (a path the file system cannot name).
            log.accept("Hengst bench: refusing the config " + propertyValue + " (" + e.getMessage()
                    + "); measuring mode off");
            return null;
        }
    }

    private static BenchConfig fromJson(Map<String, Object> m, Path base) {
        long schema = longField(m, "schema", SCHEMA);
        if (schema != SCHEMA) {
            throw new IllegalArgumentException("schema " + schema + " is not " + SCHEMA);
        }
        Object world = m.get("world");
        if (!(world instanceof String)) {
            throw new IllegalArgumentException("world is missing or not a string");
        }
        if (!(m.get("seed") instanceof Long)) {
            throw new IllegalArgumentException("seed is missing or not an integer");
        }
        long seed = (Long) m.get("seed");
        Object result = m.get("resultFile");
        if (!(result instanceof String)) {
            throw new IllegalArgumentException("resultFile is missing or not a string");
        }
        int warmup = intField(m, "warmupSeconds", 30);
        int measure = intField(m, "measureSeconds", 60);
        double degrees = numberField(m, "degreesPerSecond", 6.0);
        double pitch = numberField(m, "pitch", 0.0);
        Object first = m.containsKey("firstRun") ? m.get("firstRun") : Boolean.FALSE;
        if (!(first instanceof Boolean)) {
            throw new IllegalArgumentException("firstRun is not a boolean");
        }
        Hud hud = Hud.OFF;
        if (m.containsKey("hud")) {
            Object h = m.get("hud");
            hud = h instanceof String ? Hud.parse((String) h) : null;
            if (hud == null) {
                throw new IllegalArgumentException("hud must be \"off\", \"default\" or \"all\"");
            }
        }
        int focusWait = intField(m, "focusWaitSeconds", DEFAULT_FOCUS_WAIT_SECONDS);
        return new BenchConfig((String) world, seed, warmup, measure, degrees, pitch,
                resultPath((String) result, base), (Boolean) first, hud, focusWait);
    }

    /** A relative path that stays inside the config file's folder. */
    private static Path resultPath(String value, Path base) {
        Path rel = Paths.get(value);
        if (value.isEmpty() || rel.isAbsolute() || rel.getRoot() != null) {
            throw new IllegalArgumentException("resultFile must be a relative path");
        }
        for (Path part : rel) {
            if (part.toString().equals("..")) {
                throw new IllegalArgumentException("resultFile must stay inside the config folder");
            }
        }
        Path target = base.resolve(rel).normalize();
        if (!target.startsWith(base) || target.equals(base)) {
            throw new IllegalArgumentException("resultFile must stay inside the config folder");
        }
        return target;
    }

    private static long longField(Map<String, Object> m, String key, long fallback) {
        if (!m.containsKey(key)) {
            return fallback;
        }
        if (!(m.get(key) instanceof Long)) {
            throw new IllegalArgumentException(key + " is not an integer");
        }
        return (Long) m.get(key);
    }

    private static int intField(Map<String, Object> m, String key, int fallback) {
        long v = longField(m, key, fallback);
        if (v < Integer.MIN_VALUE || v > Integer.MAX_VALUE) {
            throw new IllegalArgumentException(key + " is out of range");
        }
        return (int) v;
    }

    private static double numberField(Map<String, Object> m, String key, double fallback) {
        if (!m.containsKey(key)) {
            return fallback;
        }
        Object v = m.get(key);
        if (!(v instanceof Long) && !(v instanceof Double)) {
            throw new IllegalArgumentException(key + " is not a number");
        }
        return ((Number) v).doubleValue();
    }

    public String world() {
        return world;
    }

    public long seed() {
        return seed;
    }

    public int warmupSeconds() {
        return warmupSeconds;
    }

    public int measureSeconds() {
        return measureSeconds;
    }

    public double degreesPerSecond() {
        return degreesPerSecond;
    }

    public double pitch() {
        return pitch;
    }

    /** Absolute path of the result file. */
    public Path resultFile() {
        return resultFile;
    }

    public boolean firstRun() {
        return firstRun;
    }

    public Hud hud() {
        return hud;
    }

    public int focusWaitSeconds() {
        return focusWaitSeconds;
    }
}
