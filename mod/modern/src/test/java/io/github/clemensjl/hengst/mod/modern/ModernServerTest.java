package io.github.clemensjl.hengst.mod.modern;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;

import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.Test;

/** Which server the core sees (spec 9.2): the typed address, and the host a transfer actually connected to. */
class ModernServerTest {
    @AfterEach
    void reset() {
        ModernPlatform.onConnect(null, null);
    }

    @Test
    void a_lan_guest_has_the_hosts_address_and_the_lan_host_none() {
        assertEquals("192.168.178.20:51234", ModernPlatform.serverAddress(true, false, "192.168.178.20:51234"),
                "a guest joined from the LAN list: the entry's address");
        assertNull(ModernPlatform.serverAddress(true, true, null), "the world opened to LAN: single player");
        assertNull(ModernPlatform.serverAddress(true, true, "192.168.178.20:51234"),
                "hosting wins even with a server entry left over");
        assertNull(ModernPlatform.serverAddress(false, false, "mc.example.net"), "no world yet");
        assertNull(ModernPlatform.serverAddress(true, false, null), "no entry");
    }

    @Test
    void the_connected_host_counts_only_for_the_entry_it_was_recorded_with() {
        Object entry = new Object();
        assertNull(ModernPlatform.serverTarget(true, false, entry), "nothing recorded");
        ModernPlatform.onConnect(entry, "mc.example.net");
        assertEquals("mc.example.net", ModernPlatform.serverTarget(true, false, entry));
        ModernPlatform.onConnect(entry, "lobby.listed.example");
        assertEquals("lobby.listed.example", ModernPlatform.serverTarget(true, false, entry),
                "a transfer keeps the entry and records the new host");
        assertNull(ModernPlatform.serverTarget(true, false, new Object()), "another entry: a stale host is not used");
        assertNull(ModernPlatform.serverTarget(true, true, entry), "single player and LAN host: no server");
        assertNull(ModernPlatform.serverTarget(false, false, entry), "no world");
        assertNull(ModernPlatform.serverTarget(true, false, null));
    }
}
