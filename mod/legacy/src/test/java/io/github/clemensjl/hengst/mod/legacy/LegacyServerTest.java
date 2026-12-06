package io.github.clemensjl.hengst.mod.legacy;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;

import org.junit.jupiter.api.Test;

/** Which server the core sees on 1.8.9 (spec 9.2); 1.8.9 has no transfer packet, so only the typed address counts. */
class LegacyServerTest {
    @Test
    void a_lan_guest_has_the_hosts_address_and_the_lan_host_none() {
        assertEquals("192.168.178.20:51234", LegacyPlatform.serverAddress(true, false, "192.168.178.20:51234"),
                "a guest joined from the LAN list: the entry's address");
        assertNull(LegacyPlatform.serverAddress(true, true, null), "the world opened to LAN: single player");
        assertNull(LegacyPlatform.serverAddress(true, true, "192.168.178.20:51234"),
                "hosting wins even with a server entry left over");
        assertNull(LegacyPlatform.serverAddress(false, false, "mc.example.net"), "no world yet");
        assertNull(LegacyPlatform.serverAddress(true, false, null), "no entry");
    }
}
