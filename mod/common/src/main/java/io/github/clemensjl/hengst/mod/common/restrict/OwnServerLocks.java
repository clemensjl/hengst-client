package io.github.clemensjl.hengst.mod.common.restrict;

import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.RestrictionPolicy;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.function.Consumer;

/**
 * The player's own off switch per server (spec 9.2), in {@code settings.json} under {@link #KEY}:
 * {@code {"<normalized host>": ["<lockable id>", ...]}}. Only ever stricter: it can lock lockable features on exactly
 * that host (no subdomain rule), never lift a lock of the shipped list or switch anything on. Read with limits: at most
 * {@link #MAX_HOSTS} hosts, each in normalized form, ids only from {@link Lockable}; anything else is dropped with a
 * warning (values quoted short and printable). Client thread only.
 */
public final class OwnServerLocks implements RestrictionPolicy {
    public static final String KEY = "serverLocks";
    static final int MAX_HOSTS = 256;

    private final TreeMap<String, TreeSet<String>> locks = new TreeMap<String, TreeSet<String>>();
    private String cachedServer;
    private String cachedHost;

    private OwnServerLocks() {}

    /** Never throws; null (no entry yet) gives no locks without a warning. */
    public static OwnServerLocks fromJson(Object value, Consumer<String> warn) {
        OwnServerLocks out = new OwnServerLocks();
        if (value == null) {
            return out;
        }
        if (!(value instanceof Map)) {
            warn.accept("Hengst: settings.json: \"" + KEY + "\" is not an object, own server locks ignored");
            return out;
        }
        int problems = 0;
        for (Map.Entry<?, ?> e : ((Map<?, ?>) value).entrySet()) {
            Object key = e.getKey();
            String host = key instanceof String ? HostNames.normalize((String) key) : null;
            if (host == null || !host.equals(key) || !(e.getValue() instanceof List)) {
                problems++;
                continue;
            }
            if (out.locks.size() >= MAX_HOSTS && !out.locks.containsKey(host)) {
                warn.accept("Hengst: settings.json: more than " + MAX_HOSTS + " servers with own locks, the rest is ignored");
                break;
            }
            for (Object id : (List<?>) e.getValue()) {
                if (id instanceof String && Lockable.is((String) id)) {
                    out.locks.computeIfAbsent(host, h -> new TreeSet<String>()).add((String) id);
                } else {
                    problems++;
                }
            }
        }
        if (problems > 0) {
            warn.accept("Hengst: settings.json: " + problems + " own server lock entries are not valid, ignored");
        }
        return out;
    }

    public boolean locked(String host, String id) {
        Set<String> ids = host == null ? null : locks.get(host);
        return ids != null && ids.contains(id);
    }

    public Set<String> ids(String host) {
        Set<String> ids = locks.get(host);
        return ids == null ? Collections.<String>emptySet() : Collections.unmodifiableSet(ids);
    }

    public Set<String> hosts() {
        return Collections.unmodifiableSet(locks.keySet());
    }

    /**
     * Sets or clears one lock. Returns whether something changed; false also when a new host would exceed
     * {@link #MAX_HOSTS}.
     *
     * @throws IllegalArgumentException for a host not in normalized form or an id that is not lockable
     */
    public boolean set(String host, String id, boolean lock) {
        if (host == null || !host.equals(HostNames.normalize(host))) {
            throw new IllegalArgumentException("not a normalized host");
        }
        if (!Lockable.is(id)) {
            throw new IllegalArgumentException("not a lockable feature: " + ServerRestrictions.quote(id));
        }
        TreeSet<String> ids = locks.get(host);
        if (!lock) {
            if (ids == null || !ids.remove(id)) {
                return false;
            }
            if (ids.isEmpty()) {
                locks.remove(host);
            }
            return true;
        }
        if (ids == null) {
            if (locks.size() >= MAX_HOSTS) {
                return false;
            }
            ids = new TreeSet<String>();
            locks.put(host, ids);
        }
        return ids.add(id);
    }

    /** The form for settings.json, hosts and ids sorted. */
    public Object toJson() {
        Map<String, Object> out = new TreeMap<String, Object>();
        for (Map.Entry<String, TreeSet<String>> e : locks.entrySet()) {
            out.put(e.getKey(), new ArrayList<Object>(e.getValue()));
        }
        return out;
    }

    /** The normalized host of a raw address, cached for the last address; null if it is none. */
    public String hostOf(String server) {
        if (server == null) {
            return null;
        }
        if (!server.equals(cachedServer)) {
            cachedHost = HostNames.normalize(server);
            cachedServer = server;
        }
        return cachedHost;
    }

    @Override
    public boolean restricted(Feature feature, String server) {
        return Lockable.is(feature.id()) && locked(hostOf(server), feature.id());
    }
}
