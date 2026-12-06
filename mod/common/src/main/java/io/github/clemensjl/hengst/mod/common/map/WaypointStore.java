package io.github.clemensjl.hengst.mod.common.map;

import io.github.clemensjl.hengst.mod.common.config.AtomicFiles;
import io.github.clemensjl.hengst.mod.common.files.IoWorker;
import io.github.clemensjl.hengst.mod.common.files.SafeFiles;
import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.charset.CharacterCodingException;
import java.nio.charset.CodingErrorAction;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.time.Clock;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.ConcurrentLinkedQueue;

/**
 * Waypoint files: {@code <config>/hengst/waypoints/<hash>.json}, one per server or world. The name is
 * {@link SafeFiles#hashedName} of the key (kind, zero character, normalized host or save folder), never the key itself.
 * Reading and writing run on the {@link IoWorker}; results come back through {@link #poll} on the client thread.
 *
 * <ul>
 *   <li>A missing file is an empty list. A file over {@link WaypointCodec#MAX_BYTES} or one that does not parse is
 *       renamed to {@code .broken-<time>} ({@link AtomicFiles#backupBroken}) and the list starts empty.</li>
 *   <li>A file that exists but cannot be read (or moved aside) makes the list read only: it is never overwritten.</li>
 *   <li>Writes are atomic ({@link AtomicFiles#writeUtf8}). The store never deletes a file.</li>
 * </ul>
 */
public final class WaypointStore {
    static final String KIND = "waypoints";

    /** One load result. {@code warning} is a log line for the client thread, or null. */
    public static final class Loaded {
        private final String key;
        private final List<Waypoint> points;
        private final boolean readOnly;
        private final String warning;

        Loaded(String key, List<Waypoint> points, boolean readOnly, String warning) {
            this.key = key;
            this.points = points;
            this.readOnly = readOnly;
            this.warning = warning;
        }

        public String key() {
            return key;
        }

        public List<Waypoint> points() {
            return points;
        }

        public boolean readOnly() {
            return readOnly;
        }

        public String warning() {
            return warning;
        }
    }

    private final Path config;
    private final IoWorker io;
    private final Clock clock;
    private final ConcurrentLinkedQueue<Loaded> results = new ConcurrentLinkedQueue<Loaded>();
    private final ConcurrentLinkedQueue<String> warnings = new ConcurrentLinkedQueue<String>();

    public WaypointStore(Path config, IoWorker io, Clock clock) {
        this.config = config;
        this.io = io;
        this.clock = clock;
    }

    /** Starts loading the list of {@code key}; the result arrives through {@link #poll}. False if the queue is full. */
    public boolean load(String key) {
        return io.submit(() -> results.add(read(key)));
    }

    /** A finished load, or null. Client thread. */
    public Loaded poll() {
        return results.poll();
    }

    /** A failed save as a log line, or null. Client thread. */
    public String pollWarning() {
        return warnings.poll();
    }

    /**
     * {@link #save}, and if the file thread is full, first dropping the decoding work waiting there (leaving a world,
     * a lock, the client stopping: the save comes first).
     */
    public boolean saveFirst(String key, String json) {
        if (save(key, json)) {
            return true;
        }
        io.dropBulk();
        return save(key, json);
    }

    /** Writes {@code json} as the list of {@code key}; failures arrive through {@link #pollWarning}. */
    public boolean save(String key, String json) {
        return io.submit(() -> {
            try {
                Path dir = SafeFiles.folder(config, "hengst", "waypoints");
                AtomicFiles.writeUtf8(SafeFiles.inside(dir, SafeFiles.hashedName(KIND, key)), json);
            } catch (IOException | RuntimeException e) {
                warnings.add("could not save waypoints: " + e.getClass().getSimpleName());
            }
        });
    }

    private Loaded read(String key) {
        Path file;
        try {
            Path dir = config.toAbsolutePath().normalize().resolve("hengst").resolve("waypoints");
            file = SafeFiles.inside(dir, SafeFiles.hashedName(KIND, key));
        } catch (IOException e) {
            return new Loaded(key, Collections.<Waypoint>emptyList(), true, "waypoint file refused: " + e.getMessage());
        }
        if (!Files.exists(file, LinkOption.NOFOLLOW_LINKS)) {
            return new Loaded(key, Collections.<Waypoint>emptyList(), false, null);
        }
        String text;
        try {
            if (!Files.isRegularFile(file, LinkOption.NOFOLLOW_LINKS)) {
                throw new IOException("not a regular file");
            }
            text = readBounded(file);
        } catch (IOException e) {
            return new Loaded(key, Collections.<Waypoint>emptyList(), true,
                    "waypoint file unreadable, kept read only: " + e.getClass().getSimpleName());
        }
        try {
            if (text == null) {
                throw new WaypointCodec.BrokenFile("too large");
            }
            return new Loaded(key, WaypointCodec.parse(text), false, null);
        } catch (WaypointCodec.BrokenFile broken) {
            try {
                AtomicFiles.backupBroken(file, clock);
                return new Loaded(key, Collections.<Waypoint>emptyList(), false,
                        "waypoint file broken (" + broken.getMessage() + "), moved aside");
            } catch (IOException e) {
                return new Loaded(key, Collections.<Waypoint>emptyList(), true,
                        "waypoint file broken and could not be moved aside, kept read only");
            }
        }
    }

    /** The file as UTF-8, or null if it is larger than the limit (not read past it); bad UTF-8 is an IOException. */
    private static String readBounded(Path file) throws IOException {
        byte[] buf = new byte[WaypointCodec.MAX_BYTES + 1];
        int n = 0;
        try (InputStream in = Files.newInputStream(file, LinkOption.NOFOLLOW_LINKS)) {
            int r;
            while (n < buf.length && (r = in.read(buf, n, buf.length - n)) > 0) {
                n += r;
            }
        }
        if (n > WaypointCodec.MAX_BYTES) {
            return null;
        }
        try {
            return StandardCharsets.UTF_8.newDecoder().onMalformedInput(CodingErrorAction.REPORT)
                    .onUnmappableCharacter(CodingErrorAction.REPORT).decode(ByteBuffer.wrap(buf, 0, n)).toString();
        } catch (CharacterCodingException e) {
            return "\u0000"; // not text: parsing fails and the file is moved aside as broken
        }
    }
}
