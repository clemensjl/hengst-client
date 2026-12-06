package io.github.clemensjl.hengst.mod.common.shots;

import io.github.clemensjl.hengst.mod.common.chat.ChatText;
import io.github.clemensjl.hengst.mod.common.files.SafeFiles;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

/**
 * The game's screenshot folder, read only (feature 43). Lists the PNG files directly in it (no subfolders, no
 * symbolic links or other reparse points; nothing if the folder itself is a link or junction), newest first, at most {@link #MAX_FILES}; reads one file up to {@link #MAX_BYTES}. The mod never
 * writes, renames, deletes or sends anything here. Runs on the file thread.
 */
public final class ScreenshotLibrary {
    public static final int MAX_FILES = 500;
    /** How many folder entries are looked at, at most. */
    static final int MAX_ENTRIES = 20_000;
    public static final int MAX_BYTES = 48 * 1024 * 1024;
    static final int MAX_DISPLAY_NAME = 64;

    /** One screenshot: its cleaned display name, file, change time and size. */
    public static final class Shot {
        private final String name;
        private final Path path;
        private final long modified;
        private final long size;

        Shot(String name, Path path, long modified, long size) {
            this.name = name;
            this.path = path;
            this.modified = modified;
            this.size = size;
        }

        public String name() {
            return name;
        }

        public Path path() {
            return path;
        }

        public long modified() {
            return modified;
        }

        public long size() {
            return size;
        }
    }

    private ScreenshotLibrary() {}

    public static List<Shot> list(Path dir) {
        try {
            if (dir == null || !Files.isDirectory(dir, LinkOption.NOFOLLOW_LINKS) || SafeFiles.linked(dir)) {
                return Collections.emptyList(); // also a junction or other link in place of the folder
            }
        } catch (IOException | RuntimeException e) {
            return Collections.emptyList();
        }
        List<Shot> shots = new ArrayList<Shot>();
        int seen = 0;
        try (DirectoryStream<Path> stream = Files.newDirectoryStream(dir)) {
            for (Path p : stream) {
                if (++seen > MAX_ENTRIES) {
                    break;
                }
                Path file = p.getFileName();
                if (file == null) {
                    continue;
                }
                String raw = file.toString();
                if (!raw.toLowerCase(Locale.ROOT).endsWith(".png")) {
                    continue;
                }
                BasicFileAttributes a;
                try {
                    a = Files.readAttributes(p, BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS);
                } catch (IOException e) {
                    continue;
                }
                if (!a.isRegularFile() || a.isSymbolicLink() || a.isOther()) {
                    continue;
                }
                String name = ChatText.clean(raw, MAX_DISPLAY_NAME);
                shots.add(new Shot(name.isEmpty() ? "?" : name, p, a.lastModifiedTime().toMillis(), a.size()));
            }
        } catch (IOException | RuntimeException e) {
            // an unreadable folder lists what was read so far
        }
        Collections.sort(shots, (x, y) -> x.modified != y.modified ? Long.compare(y.modified, x.modified)
                : x.name.compareTo(y.name));
        return shots.size() > MAX_FILES ? new ArrayList<Shot>(shots.subList(0, MAX_FILES)) : shots;
    }

    /** The file's bytes; refused if it became a link, is not a file or is larger than {@link #MAX_BYTES}. */
    public static byte[] read(Shot shot) throws IOException {
        Path p = shot.path();
        if (!Files.isRegularFile(p, LinkOption.NOFOLLOW_LINKS)) {
            throw new IOException("not a file");
        }
        long size = Files.size(p);
        if (size > MAX_BYTES) {
            throw new IOException("too large");
        }
        byte[] buf = new byte[(int) size];
        int n = 0;
        try (InputStream in = Files.newInputStream(p, LinkOption.NOFOLLOW_LINKS)) {
            int r;
            while (n < buf.length && (r = in.read(buf, n, buf.length - n)) > 0) {
                n += r;
            }
            if (in.read() >= 0) {
                throw new IOException("file grew while reading");
            }
        }
        return n == buf.length ? buf : java.util.Arrays.copyOf(buf, n);
    }
}
