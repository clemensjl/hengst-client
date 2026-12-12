package io.github.clemensjl.hengst.mod.common.restrict;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import org.junit.jupiter.api.Test;

/** Spec 9.2: the address as the player typed it, reduced to the host that list entries and own locks are keyed by. */
class HostNamesTest {
    @Test void lower_case_port_and_trailing_dot_are_removed() {
        assertEquals("mc.hypixel.net", HostNames.normalize("MC.Hypixel.NET"));
        assertEquals("mc.hypixel.net", HostNames.normalize("mc.hypixel.net:25565"));
        assertEquals("mc.hypixel.net", HostNames.normalize("mc.hypixel.net."));
        assertEquals("mc.hypixel.net", HostNames.normalize("  mc.hypixel.net.:25565 "));
        assertEquals("localhost", HostNames.normalize("localhost"));
        assertEquals("my_server.example", HostNames.normalize("my_server.example"));
    }

    @Test void ipv4_and_ipv6_are_kept_exact_with_ipv6_in_brackets() {
        assertEquals("203.0.113.7", HostNames.normalize("203.0.113.7:25565"));
        assertEquals("[2001:db8::1]", HostNames.normalize("[2001:DB8::1]:25565"));
        assertEquals("[2001:db8::1]", HostNames.normalize("[2001:db8::1]"));
        assertEquals("[2001:db8::1]", HostNames.normalize("2001:db8::1"));
        assertEquals("[::ffff:203.0.113.7]", HostNames.normalize("[::ffff:203.0.113.7]"));
        assertTrue(HostNames.isIp("203.0.113.7"));
        assertTrue(HostNames.isIp("[2001:db8::1]"));
        assertFalse(HostNames.isIp("mc.hypixel.net"));
        assertFalse(HostNames.isIp("1.2.3.example"));
    }

    @Test void anything_else_is_not_a_host() {
        assertNull(HostNames.normalize(null));
        assertNull(HostNames.normalize(""));
        assertNull(HostNames.normalize("   "));
        assertNull(HostNames.normalize("."));
        assertNull(HostNames.normalize(":25565"));
        assertNull(HostNames.normalize("a..b"));
        assertNull(HostNames.normalize(".example.net"));
        assertNull(HostNames.normalize("exa mple.net"));
        assertNull(HostNames.normalize("example.net/../../x"));
        assertNull(HostNames.normalize("%s%n.example.net"));
        assertNull(HostNames.normalize("ex\u0000ample.net"));
        assertNull(HostNames.normalize("[2001:db8::1"));
        assertNull(HostNames.normalize("[2001:db8::g]"));
        assertNull(HostNames.normalize("[]"));
        assertNull(HostNames.normalize(":"));
        assertNull(HostNames.normalize("­:25565"), "a host that maps to nothing");
    }

    /**
     * The games' own parsers are more lenient than the earlier check, and an address that gets no host gets no lock:
     * whatever the game can still connect to must map to the host. 1.21.11 and 26.3 split host and port with Guava's
     * HostAndPort and convert the host with IDN.toASCII; 1.8.9 splits on ':' (a trailing empty part is dropped), takes
     * an unreadable port as 25565 and converts the host with IDN.toASCII as well.
     */
    @Test void forms_the_game_still_connects_with_map_to_the_host() {
        assertEquals("hypixel.net", HostNames.normalize("hypixel.net:"), "empty port");
        assertEquals("hypixel.net", HostNames.normalize("hypixel.net:025565"), "port with a leading zero");
        assertEquals("hypixel.net", HostNames.normalize("hypixel.net:abc"), "1.8.9: unreadable port, default 25565");
        assertEquals("hypixel.net", HostNames.normalize("hypixel.net:123456"));
        assertEquals("hypixel.net", HostNames.normalize("HYPIXEL.NET.:"));
        assertEquals("hypixel.net",
                HostNames.normalize("ｈｙｐｉｘｅｌ．ｎｅｔ"), "full width");
        assertEquals("hypixel.net", HostNames.normalize("hy­pixel.net"), "soft hyphen");
        assertEquals("mc.hypixel.net", HostNames.normalize("mc。hypixel.net:25565"), "ideographic full stop");
        assertEquals("xn--exmple-cua.net", HostNames.normalize("exämple.net"), "IDN as the game resolves it");
        assertEquals("[2001:db8::1]", HostNames.normalize("[2001:db8::1]:"));
        assertEquals("[2001:db8::1]", HostNames.normalize("[2001:db8::1]x"), "1.8.9 ignores what follows the bracket");
    }

    @Test void too_long_input_is_refused_before_any_work() {
        StringBuilder label = new StringBuilder();
        for (int i = 0; i < 63; i++) label.append('a');
        String host = label + "." + label + "." + label + "." + label.substring(0, 61); // 253 characters
        assertEquals(253, host.length());
        assertEquals(host, HostNames.normalize(host));
        assertNull(HostNames.normalize(host + "a"));
        StringBuilder huge = new StringBuilder();
        for (int i = 0; i < 100_000; i++) huge.append('a');
        assertNull(HostNames.normalize(huge.toString()));
        assertNull(HostNames.normalize(label + "a.example.net"), "a label longer than 63");
        assertNull(HostNames.normalize(host + "a:25565"), "the length limit holds after the port is gone");
    }

    @Test void names_match_themselves_and_their_subdomains_ips_only_exactly() {
        assertTrue(HostNames.matches("hypixel.net", "hypixel.net"));
        assertTrue(HostNames.matches("mc.hypixel.net", "hypixel.net"));
        assertTrue(HostNames.matches("a.b.hypixel.net", "hypixel.net"));
        assertFalse(HostNames.matches("nothypixel.net", "hypixel.net"));
        assertFalse(HostNames.matches("hypixel.net.evil.example", "hypixel.net"));
        assertFalse(HostNames.matches("hypixel.net", "mc.hypixel.net"));
        assertTrue(HostNames.matches("203.0.113.7", "203.0.113.7"));
        assertFalse(HostNames.matches("1.203.0.113.7", "203.0.113.7"));
        assertFalse(HostNames.matches("10.0.113.7", "113.7"));
        assertTrue(HostNames.matches("[2001:db8::1]", "[2001:db8::1]"));
        assertFalse(HostNames.matches("[2001:db8::2]", "[2001:db8::1]"));
    }
}
