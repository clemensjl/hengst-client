package io.github.clemensjl.hengst.mod.common.restrict;

/**
 * Spec 9.2: reduces a server address as the player typed it to the host that list entries and own locks are keyed by.
 * Lower case, port removed, one trailing dot removed, IPv6 in brackets. Anything that is not a plain host name or IP
 * address gives null, and null matches nothing. The result is only ever compared with other strings: never used as a
 * path, a command or a format string.
 */
public final class HostNames {
    /** Longer raw input is refused before any work (a host is at most 253 characters, plus port and brackets). */
    static final int MAX_RAW = 300;
    static final int MAX_HOST = 253;
    private static final int MAX_LABEL = 63;
    private static final int MAX_IPV6 = 45;

    private HostNames() {}

    /** The normalized host, or null if the address is none. */
    public static String normalize(String raw) {
        if (raw == null || raw.length() > MAX_RAW) {
            return null;
        }
        String s = raw.trim();
        if (s.isEmpty()) {
            return null;
        }
        for (int i = 0; i < s.length(); i++) {
            char ch = s.charAt(i);
            if (ch <= 0x20 || ch >= 0x7F) {
                return null; // ASCII only, no spaces or control characters
            }
        }
        s = s.toLowerCase(java.util.Locale.ROOT);
        if (s.charAt(0) == '[') {
            int close = s.indexOf(']');
            if (close < 0) {
                return null;
            }
            String rest = s.substring(close + 1);
            if (!rest.isEmpty() && !(rest.charAt(0) == ':' && isPort(rest.substring(1)))) {
                return null;
            }
            return ipv6(s.substring(1, close));
        }
        int colon = s.indexOf(':');
        if (colon >= 0) {
            if (s.indexOf(':', colon + 1) >= 0) {
                return ipv6(s); // a bare IPv6 address (it cannot carry a port)
            }
            if (!isPort(s.substring(colon + 1))) {
                return null;
            }
            s = s.substring(0, colon);
        }
        if (s.endsWith(".")) {
            s = s.substring(0, s.length() - 1);
        }
        return validName(s) ? s : null;
    }

    /** Whether a normalized host is an IP address (IPv4 with four numeric parts, or IPv6 in brackets). */
    public static boolean isIp(String host) {
        if (host.startsWith("[")) {
            return true;
        }
        int parts = 0;
        int digits = 0;
        for (int i = 0; i <= host.length(); i++) {
            if (i == host.length() || host.charAt(i) == '.') {
                if (digits == 0 || digits > 3) {
                    return false;
                }
                parts++;
                digits = 0;
            } else if (host.charAt(i) >= '0' && host.charAt(i) <= '9') {
                digits++;
            } else {
                return false;
            }
        }
        return parts == 4;
    }

    /**
     * Whether the normalized host falls under the normalized entry: the same name or a subdomain of it; IP addresses
     * only exactly.
     */
    public static boolean matches(String host, String entry) {
        if (host.equals(entry)) {
            return true;
        }
        if (isIp(host) || isIp(entry)) {
            return false;
        }
        return host.length() > entry.length() + 1 && host.endsWith(entry)
                && host.charAt(host.length() - entry.length() - 1) == '.';
    }

    private static boolean isPort(String p) {
        if (p.isEmpty() || p.length() > 5) {
            return false;
        }
        for (int i = 0; i < p.length(); i++) {
            if (p.charAt(i) < '0' || p.charAt(i) > '9') {
                return false;
            }
        }
        return true;
    }

    private static String ipv6(String inner) {
        if (inner.length() < 2 || inner.length() > MAX_IPV6 || inner.indexOf(':') < 0) {
            return null;
        }
        for (int i = 0; i < inner.length(); i++) {
            char ch = inner.charAt(i);
            boolean ok = (ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f') || ch == ':' || ch == '.';
            if (!ok) {
                return null;
            }
        }
        return "[" + inner + "]";
    }

    private static boolean validName(String s) {
        if (s.isEmpty() || s.length() > MAX_HOST) {
            return false;
        }
        int label = 0;
        for (int i = 0; i < s.length(); i++) {
            char ch = s.charAt(i);
            if (ch == '.') {
                if (label == 0) {
                    return false;
                }
                label = 0;
                continue;
            }
            boolean ok = (ch >= 'a' && ch <= 'z') || (ch >= '0' && ch <= '9') || ch == '-' || ch == '_';
            if (!ok || ++label > MAX_LABEL) {
                return false;
            }
        }
        return label > 0;
    }
}
