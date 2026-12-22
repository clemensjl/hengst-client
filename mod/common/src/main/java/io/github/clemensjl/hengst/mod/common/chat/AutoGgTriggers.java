package io.github.clemensjl.hengst.mod.common.chat;

import io.github.clemensjl.hengst.mod.common.json.Json;
import io.github.clemensjl.hengst.mod.common.json.JsonException;
import io.github.clemensjl.hengst.mod.common.restrict.HostNames;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.function.Consumer;

/**
 * The AutoGG triggers per server (46): {@code hengst/autogg-triggers.json}, schema 1, shipped in the jar and read once
 * at start. An entry names normalized hosts (a host matches itself and its subdomains, like the server list of M4)
 * and the line starts that mark the end of a game there. A trigger is compared literally with the start of a chat
 * line after leading spaces, formatting codes and control characters: never a pattern.
 *
 * <p>Read with fixed limits: at most {@link #MAX_BYTES} characters, {@link #MAX_SERVERS} entries, {@link #MAX_HOSTS}
 * hosts and {@link #MAX_TRIGGERS} triggers per entry, each trigger {@link #MIN_TRIGGER} to {@link #MAX_TRIGGER}
 * printable characters without formatting codes. Bad entries are skipped and logged (at most {@link #MAX_WARNINGS}
 * lines, values quoted short and printable); a broken file gives no triggers. Client thread (the one-entry cache).
 */
public final class AutoGgTriggers {
    public static final String RESOURCE = "/hengst/autogg-triggers.json";
    static final int MAX_BYTES = 16_384;
    static final int MAX_SERVERS = 64;
    static final int MAX_HOSTS = 16;
    static final int MAX_TRIGGERS = 16;
    static final int MIN_TRIGGER = 4;
    static final int MAX_TRIGGER = 64;
    static final int MAX_WARNINGS = 8;
    private static final int QUOTE = 40;
    private static final String[] NONE = new String[0];

    private final List<String[]> hosts;
    private final List<String[]> triggers;
    private String cachedServer;
    private String[] cachedTriggers = NONE;

    private AutoGgTriggers(List<String[]> hosts, List<String[]> triggers) {
        this.hosts = hosts;
        this.triggers = triggers;
    }

    /** No triggers at all. */
    public static AutoGgTriggers none() {
        return new AutoGgTriggers(new ArrayList<String[]>(), new ArrayList<String[]>());
    }

    /** Reads the list shipped in the jar; any failure gives no triggers and one warning. */
    public static AutoGgTriggers loadShipped(Consumer<String> warn) {
        try (InputStream in = AutoGgTriggers.class.getResourceAsStream(RESOURCE)) {
            if (in == null) {
                return parse(null, warn);
            }
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] buf = new byte[4096];
            int n;
            while ((n = in.read(buf)) > 0 && out.size() <= MAX_BYTES) {
                out.write(buf, 0, n);
            }
            return parse(new String(out.toByteArray(), StandardCharsets.UTF_8), warn);
        } catch (IOException | RuntimeException e) {
            warn.accept("Hengst: the AutoGG list cannot be read, AutoGG is off: " + e.getClass().getName());
            return none();
        }
    }

    /** Never throws; see the class comment for the limits. */
    public static AutoGgTriggers parse(String json, Consumer<String> warn) {
        Warnings w = new Warnings(warn);
        AutoGgTriggers out = none();
        if (json == null) {
            w.add("the AutoGG list is missing, AutoGG is off");
            return out;
        }
        if (json.length() > MAX_BYTES) {
            w.add("the AutoGG list is larger than " + MAX_BYTES + " characters, AutoGG is off");
            return out;
        }
        Object root;
        try {
            root = Json.parse(json);
        } catch (JsonException | RuntimeException e) {
            w.add("the AutoGG list is not valid JSON, AutoGG is off");
            return out;
        }
        if (!(root instanceof Map)) {
            w.add("the AutoGG list is not an object, AutoGG is off");
            return out;
        }
        Map<?, ?> m = (Map<?, ?>) root;
        Object schema = m.get("schema");
        if (!(schema instanceof Long) || (Long) schema != 1L) {
            w.add("the AutoGG list has schema " + quote(schema) + ", expected 1, AutoGG is off");
            return out;
        }
        Object servers = m.get("servers");
        if (!(servers instanceof List)) {
            w.add("the AutoGG list has no list \"servers\", AutoGG is off");
            return out;
        }
        List<?> list = (List<?>) servers;
        for (int i = 0; i < list.size(); i++) {
            if (out.hosts.size() >= MAX_SERVERS) {
                w.add("the AutoGG list has more than " + MAX_SERVERS + " entries, the rest is ignored");
                break;
            }
            readEntry(list.get(i), i, out, w);
        }
        return out;
    }

    private static void readEntry(Object o, int index, AutoGgTriggers out, Warnings w) {
        String where = "AutoGG entry " + index;
        if (!(o instanceof Map)) {
            w.add(where + " is not an object, skipped");
            return;
        }
        Map<?, ?> e = (Map<?, ?>) o;
        List<String> hs = new ArrayList<String>();
        Object rawHosts = e.get("hosts");
        if (rawHosts instanceof List) {
            List<?> hl = (List<?>) rawHosts;
            for (int k = 0; k < hl.size() && k < MAX_HOSTS; k++) {
                Object h = hl.get(k);
                String host = h instanceof String ? HostNames.normalize((String) h) : null;
                if (host != null && host.equals(h)) {
                    hs.add(host);
                } else {
                    w.add(where + ": host " + quote(h) + " is not a host in normalized form, ignored");
                }
            }
        }
        List<String> ts = new ArrayList<String>();
        Object rawTriggers = e.get("triggers");
        if (rawTriggers instanceof List) {
            List<?> tl = (List<?>) rawTriggers;
            for (int k = 0; k < tl.size() && k < MAX_TRIGGERS; k++) {
                Object t = tl.get(k);
                if (validTrigger(t)) {
                    ts.add((String) t);
                } else {
                    w.add(where + ": trigger " + quote(t) + " is not " + MIN_TRIGGER + " to " + MAX_TRIGGER
                            + " printable characters, ignored");
                }
            }
        }
        if (hs.isEmpty() || ts.isEmpty()) {
            w.add(where + " has no valid hosts or triggers, skipped");
            return;
        }
        out.hosts.add(hs.toArray(NONE));
        out.triggers.add(ts.toArray(NONE));
    }

    private static boolean validTrigger(Object o) {
        if (!(o instanceof String)) {
            return false;
        }
        String s = (String) o;
        if (s.length() < MIN_TRIGGER || s.length() > MAX_TRIGGER || s.charAt(0) == ' ') {
            return false;
        }
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            if (c == '§' || ChatText.isControl(c) || Character.isSurrogate(c)) {
                return false;
            }
        }
        return true;
    }

    /** Number of usable entries. */
    public int serverCount() {
        return hosts.size();
    }

    /**
     * Whether the line starts with a trigger of this server (after leading spaces, formatting codes and control
     * characters, which are also skipped inside the compared part). False for null, single player and unlisted hosts.
     * Allocation free once the server's triggers are cached.
     */
    public boolean matches(String server, String line) {
        if (server == null || line == null) {
            return false;
        }
        String[] ts = triggersFor(server);
        if (ts.length == 0) {
            return false;
        }
        int start = 0;
        while (start < line.length()) {
            char c = line.charAt(start);
            if (c == '§') {
                start += 2;
            } else if (c == ' ' || ChatText.isControl(c)) {
                start++;
            } else {
                break;
            }
        }
        for (String t : ts) {
            if (startsWith(line, start, t)) {
                return true;
            }
        }
        return false;
    }

    private static boolean startsWith(String line, int from, String trigger) {
        int i = from;
        int k = 0;
        while (k < trigger.length()) {
            if (i >= line.length()) {
                return false;
            }
            char c = line.charAt(i);
            if (c == '§') {
                i += 2;
                continue;
            }
            if (ChatText.isControl(c)) {
                i++;
                continue;
            }
            if (c != trigger.charAt(k)) {
                return false;
            }
            i++;
            k++;
        }
        return true;
    }

    private String[] triggersFor(String server) {
        if (server.equals(cachedServer)) {
            return cachedTriggers;
        }
        String host = HostNames.normalize(server);
        List<String> found = new ArrayList<String>();
        if (host != null) {
            for (int i = 0; i < hosts.size(); i++) {
                for (String entry : hosts.get(i)) {
                    if (HostNames.matches(host, entry)) {
                        for (String t : triggers.get(i)) {
                            found.add(t);
                        }
                        break;
                    }
                }
            }
        }
        cachedServer = server;
        cachedTriggers = found.toArray(NONE);
        return cachedTriggers;
    }

    static String quote(Object value) {
        String s = String.valueOf(value);
        StringBuilder sb = new StringBuilder(QUOTE + 5).append('"');
        for (int i = 0; i < s.length() && i < QUOTE; i++) {
            char ch = s.charAt(i);
            sb.append(ch >= 0x20 && ch < 0x7F ? ch : '?');
        }
        if (s.length() > QUOTE) {
            sb.append("...");
        }
        return sb.append('"').toString();
    }

    private static final class Warnings {
        private final Consumer<String> out;
        private int count;

        Warnings(Consumer<String> out) {
            this.out = out;
        }

        void add(String message) {
            count++;
            if (count <= MAX_WARNINGS) {
                out.accept("Hengst: " + message);
            } else if (count == MAX_WARNINGS + 1) {
                out.accept("Hengst: further problems in the AutoGG list are not logged");
            }
        }
    }
}
