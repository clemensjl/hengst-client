package io.github.clemensjl.hengst.mod.common.map;

import io.github.clemensjl.hengst.mod.common.chat.ChatText;
import io.github.clemensjl.hengst.mod.common.json.Json;
import io.github.clemensjl.hengst.mod.common.json.JsonException;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * The waypoint file format: {@code {"schema":1,"points":[{"name","x","y","z","dim","visible"}]}}. Reading treats the
 * file as foreign input: at most {@link #MAX_BYTES} characters and {@link #MAX_POINTS} points, else the whole file is
 * broken; a point with a missing or out-of-range field is dropped; a name is cleaned like chat text and cut to
 * {@link #MAX_NAME}; a dimension keeps only {@code a-z 0-9 _ . : / -}. Pure, any thread.
 */
public final class WaypointCodec {
    public static final int MAX_BYTES = 64 * 1024;
    public static final int MAX_POINTS = 200;
    public static final int MAX_NAME = 32;
    public static final int MAX_DIMENSION = 64;
    static final int MAX_XZ = 30_000_000;
    static final int MIN_Y = -2048;
    static final int MAX_Y = 2048;
    static final String DEFAULT_NAME = "Waypoint";
    static final String UNKNOWN_DIMENSION = "unknown";

    /** The file cannot be used as a whole. */
    public static final class BrokenFile extends Exception {
        BrokenFile(String why) {
            super(why);
        }
    }

    private WaypointCodec() {}

    public static List<Waypoint> parse(String text) throws BrokenFile {
        if (text == null || text.length() > MAX_BYTES) {
            throw new BrokenFile("too large");
        }
        Object root;
        try {
            root = Json.parse(text);
        } catch (JsonException | RuntimeException e) {
            throw new BrokenFile("not JSON");
        }
        if (!(root instanceof Map)) {
            throw new BrokenFile("not an object");
        }
        Map<?, ?> m = (Map<?, ?>) root;
        if (!Long.valueOf(1).equals(m.get("schema")) || !(m.get("points") instanceof List)) {
            throw new BrokenFile("unknown schema");
        }
        List<?> raw = (List<?>) m.get("points");
        if (raw.size() > MAX_POINTS) {
            throw new BrokenFile("too many points");
        }
        List<Waypoint> out = new ArrayList<Waypoint>(raw.size());
        for (Object o : raw) {
            Waypoint w = point(o);
            if (w != null) {
                out.add(w);
            }
        }
        return out;
    }

    private static Waypoint point(Object o) {
        if (!(o instanceof Map)) {
            return null;
        }
        Map<?, ?> p = (Map<?, ?>) o;
        Object name = p.get("name");
        Object dim = p.get("dim");
        Long x = whole(p.get("x"), -MAX_XZ, MAX_XZ);
        Long y = whole(p.get("y"), MIN_Y, MAX_Y);
        Long z = whole(p.get("z"), -MAX_XZ, MAX_XZ);
        if (!(name instanceof String) || !(dim instanceof String) || x == null || y == null || z == null) {
            return null;
        }
        String d = dimension((String) dim);
        if (d.equals(UNKNOWN_DIMENSION) && !UNKNOWN_DIMENSION.equals(dim)) {
            return null;
        }
        boolean visible = !Boolean.FALSE.equals(p.get("visible"));
        return new Waypoint(name((String) name), x.intValue(), y.intValue(), z.intValue(), d, visible);
    }

    private static Long whole(Object v, long min, long max) {
        if (!(v instanceof Long)) {
            return null;
        }
        long n = (Long) v;
        return n < min || n > max ? null : (Long) v;
    }

    /** A name as the mod keeps and draws it: cleaned, at most {@link #MAX_NAME}, never empty. */
    public static String name(String raw) {
        String n = ChatText.clean(raw, MAX_NAME);
        return n.isEmpty() ? DEFAULT_NAME : n;
    }

    /** The dimension if it is 1 to 64 of {@code a-z 0-9 _ . : / -} without "..", else "unknown". */
    public static String dimension(String raw) {
        if (raw == null || raw.isEmpty() || raw.length() > MAX_DIMENSION || raw.contains("..")) {
            return UNKNOWN_DIMENSION;
        }
        for (int i = 0; i < raw.length(); i++) {
            char c = raw.charAt(i);
            boolean ok = (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '_' || c == '.' || c == ':'
                    || c == '/' || c == '-';
            if (!ok) {
                return UNKNOWN_DIMENSION;
            }
        }
        return raw;
    }

    public static String write(List<Waypoint> points) {
        List<Object> list = new ArrayList<Object>(points.size());
        for (Waypoint w : points) {
            Map<String, Object> p = new LinkedHashMap<String, Object>();
            p.put("name", w.name());
            p.put("x", (long) w.x());
            p.put("y", (long) w.y());
            p.put("z", (long) w.z());
            p.put("dim", w.dimension());
            p.put("visible", w.visible());
            list.add(p);
        }
        Map<String, Object> root = new LinkedHashMap<String, Object>();
        root.put("schema", 1L);
        root.put("points", list);
        return Json.write(root);
    }
}
