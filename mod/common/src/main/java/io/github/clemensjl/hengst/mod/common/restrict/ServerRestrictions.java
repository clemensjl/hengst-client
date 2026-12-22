package io.github.clemensjl.hengst.mod.common.restrict;

import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.RestrictionPolicy;
import io.github.clemensjl.hengst.mod.common.json.Json;
import io.github.clemensjl.hengst.mod.common.json.JsonException;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.time.LocalDate;
import java.time.format.DateTimeParseException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.Consumer;

/**
 * The shipped server list (spec 9.2): {@code hengst/server-restrictions.json}, schema 1, read once at start. A listed
 * host and all its subdomains lock the entry's {@code deny} features; IP entries match only the same IP. The lock is
 * binding (the player cannot lift it) and can only switch features off: a feature outside {@link Lockable} is never
 * restricted, whatever the file says. Single player (server null) has no locks.
 *
 * <p>Read with fixed limits: at most {@link #MAX_BYTES} characters, {@link #MAX_SERVERS} entries, {@link #MAX_HOSTS}
 * hosts and {@link #MAX_DENY} ids per entry. Every entry needs hosts in normalized form, an {@code https://} source of at
 * most {@link #MAX_SOURCE} characters and a {@code checked} date; an entry without them is skipped. Unknown or
 * non-lockable ids are ignored. Each problem is logged (at most {@link #MAX_WARNINGS} lines, values quoted short and
 * printable); a broken file or another schema gives an empty list. Client thread only (the one-entry cache).
 */
public final class ServerRestrictions implements RestrictionPolicy {
    public static final String RESOURCE = "/hengst/server-restrictions.json";
    static final int MAX_BYTES = 65_536;
    static final int MAX_SERVERS = 256;
    static final int MAX_HOSTS = 16;
    static final int MAX_DENY = 32;
    static final int MAX_SOURCE = 300;
    static final int MAX_ID = 64;
    static final int MAX_WARNINGS = 8;
    private static final int QUOTE = 40;

    private final List<String[]> hosts;
    private final List<Set<String>> deny;
    private String cachedServer;
    private Set<String> cachedDenied = Collections.emptySet();

    private ServerRestrictions(List<String[]> hosts, List<Set<String>> deny) {
        this.hosts = hosts;
        this.deny = deny;
    }

    /** Reads the list shipped in the jar; any failure gives an empty list and one warning. */
    public static ServerRestrictions loadShipped(Consumer<String> warn) {
        try (InputStream in = ServerRestrictions.class.getResourceAsStream(RESOURCE)) {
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
            warn.accept("Hengst: the server list cannot be read, no server locks: " + e.getClass().getName());
            return new ServerRestrictions(new ArrayList<String[]>(), new ArrayList<Set<String>>());
        }
    }

    /** Never throws; see the class comment for the limits. */
    public static ServerRestrictions parse(String json, Consumer<String> warn) {
        Warnings w = new Warnings(warn);
        List<String[]> hosts = new ArrayList<String[]>();
        List<Set<String>> deny = new ArrayList<Set<String>>();
        ServerRestrictions empty = new ServerRestrictions(hosts, deny);
        if (json == null) {
            w.add("the server list is missing, no server locks");
            return empty;
        }
        if (json.length() > MAX_BYTES) {
            w.add("the server list is larger than " + MAX_BYTES + " characters, no server locks");
            return empty;
        }
        Object root;
        try {
            root = Json.parse(json);
        } catch (JsonException | RuntimeException e) {
            w.add("the server list is not valid JSON, no server locks");
            return empty;
        }
        if (!(root instanceof Map)) {
            w.add("the server list is not an object, no server locks");
            return empty;
        }
        Map<?, ?> m = (Map<?, ?>) root;
        Object schema = m.get("schema");
        if (!(schema instanceof Long) || (Long) schema != 1L) {
            w.add("the server list has schema " + quote(schema) + ", expected 1, no server locks");
            return empty;
        }
        Object servers = m.get("servers");
        if (!(servers instanceof List)) {
            w.add("the server list has no list \"servers\", no server locks");
            return empty;
        }
        List<?> list = (List<?>) servers;
        for (int i = 0; i < list.size(); i++) {
            if (hosts.size() >= MAX_SERVERS) {
                w.add("the server list has more than " + MAX_SERVERS + " entries, the rest is ignored");
                break;
            }
            readEntry(list.get(i), i, hosts, deny, w);
        }
        return empty;
    }

    private static void readEntry(Object o, int index, List<String[]> hosts, List<Set<String>> deny, Warnings w) {
        String where = "server list entry " + index;
        if (!(o instanceof Map)) {
            w.add(where + " is not an object, skipped");
            return;
        }
        Map<?, ?> e = (Map<?, ?>) o;
        Object source = e.get("source");
        if (!validSource(source)) {
            w.add(where + " has no https source of at most " + MAX_SOURCE + " characters, skipped");
            return;
        }
        Object checked = e.get("checked");
        if (!validDate(checked)) {
            w.add(where + " has no date \"checked\" (yyyy-mm-dd), skipped");
            return;
        }
        Object rawHosts = e.get("hosts");
        if (!(rawHosts instanceof List) || ((List<?>) rawHosts).isEmpty()) {
            w.add(where + " has no hosts, skipped");
            return;
        }
        List<String> valid = new ArrayList<String>();
        List<?> hl = (List<?>) rawHosts;
        for (int k = 0; k < hl.size(); k++) {
            if (k >= MAX_HOSTS) {
                w.add(where + " has more than " + MAX_HOSTS + " hosts, the rest is ignored");
                break;
            }
            Object h = hl.get(k);
            String host = h instanceof String ? HostNames.normalize((String) h) : null;
            if (host == null || !host.equals(h)) {
                w.add(where + ": host " + quote(h) + " is not a host in normalized form, ignored");
                continue;
            }
            if (!valid.contains(host)) {
                valid.add(host);
            }
        }
        Object rawDeny = e.get("deny");
        if (!(rawDeny instanceof List) || ((List<?>) rawDeny).isEmpty()) {
            w.add(where + " has no ids in \"deny\", skipped");
            return;
        }
        Set<String> ids = new LinkedHashSet<String>();
        List<?> dl = (List<?>) rawDeny;
        for (int k = 0; k < dl.size(); k++) {
            if (k >= MAX_DENY) {
                w.add(where + " has more than " + MAX_DENY + " ids, the rest is ignored");
                break;
            }
            Object id = dl.get(k);
            if (id instanceof String && ((String) id).length() <= MAX_ID && Lockable.is((String) id)) {
                ids.add((String) id);
            } else {
                w.add(where + ": " + quote(id) + " is not a lockable feature, ignored");
            }
        }
        if (valid.isEmpty() || ids.isEmpty()) {
            return;
        }
        hosts.add(valid.toArray(new String[0]));
        deny.add(Collections.unmodifiableSet(ids));
    }

    private static boolean validSource(Object o) {
        if (!(o instanceof String)) {
            return false;
        }
        String s = (String) o;
        if (!s.startsWith("https://") || s.length() <= "https://".length() || s.length() > MAX_SOURCE) {
            return false;
        }
        for (int i = 0; i < s.length(); i++) {
            if (s.charAt(i) <= 0x20 || s.charAt(i) >= 0x7F) {
                return false;
            }
        }
        return true;
    }

    private static boolean validDate(Object o) {
        if (!(o instanceof String) || ((String) o).length() != 10) {
            return false;
        }
        try {
            LocalDate.parse((String) o);
            return true;
        } catch (DateTimeParseException e) {
            return false;
        }
    }

    /** A short, printable form of a value from the file for a log line: never more than {@link #QUOTE} characters. */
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

    /** Collects at most {@link #MAX_WARNINGS} lines, then one line that more were suppressed. */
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
                out.accept("Hengst: further problems in the server list are not logged");
            }
        }
    }

    /** Number of usable entries. */
    public int serverCount() {
        return hosts.size();
    }

    /** The lockable ids every entry matching this address denies; empty for null or an address that is no host. */
    public Set<String> deniedIds(String server) {
        if (server == null) {
            return Collections.emptySet();
        }
        if (!server.equals(cachedServer)) {
            cachedDenied = compute(server);
            cachedServer = server;
        }
        return cachedDenied;
    }

    private Set<String> compute(String server) {
        String host = HostNames.normalize(server);
        if (host == null) {
            return Collections.emptySet();
        }
        Set<String> out = null;
        for (int i = 0; i < hosts.size(); i++) {
            for (String entry : hosts.get(i)) {
                if (HostNames.matches(host, entry)) {
                    if (out == null) {
                        out = new LinkedHashSet<String>();
                    }
                    out.addAll(deny.get(i));
                    break;
                }
            }
        }
        return out == null ? Collections.<String>emptySet() : Collections.unmodifiableSet(out);
    }

    @Override
    public boolean restricted(Feature feature, String server) {
        return Lockable.is(feature.id()) && deniedIds(server).contains(feature.id());
    }
}
