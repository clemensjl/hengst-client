package io.github.clemensjl.hengst.mod.common.chat;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.Profile;
import java.lang.management.ManagementFactory;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.Tag;
import org.junit.jupiter.api.Test;

/**
 * The M6 queries a frame can ask (tab list, nametag, chat redraw on search) allocate nothing in the steady state: the
 * name queries answer the same string when nothing changes, the search compares in place. Runs with -Xint.
 */
@Tag("interpreted")
class ChatAllocationTest {
    private static final com.sun.management.ThreadMXBean MX =
            (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
    private static final int N = 20000;

    final Profile profile = new Profile();
    final ChatTweak chat = new ChatTweak();
    final NametagTweak tags = new NametagTweak();
    final NickHiderTweak nick = new NickHiderTweak();

    private static long allocated() {
        return MX.getThreadAllocatedBytes(Thread.currentThread().getId());
    }

    @AfterEach void tearDown() {
        for (String id : new String[] {"chat", "nametags", "nick_hider"}) profile.module(id).setEnabled(false);
        M6Support.publishAll(profile, chat, tags, nick);
    }

    @Test void the_frame_queries_allocate_nothing_on_and_off() {
        String line = "<Alex> the quick brown fox jumps over the lazy dog";
        // The game builds the shown name anew in every frame: equal text, a new string. The own name is replaced.
        String[] names = new String[16];
        for (int i = 0; i < names.length; i++) names[i] = new String("§6[VIP] Steve");
        for (int round = 0; round < 2; round++) {
            boolean on = round == 1;
            for (String id : new String[] {"chat", "nametags", "nick_hider"}) profile.module(id).setEnabled(on);
            M6Support.publishAll(profile, chat, tags, nick);
            chat.setQuery("lazy");
            boolean any = false;
            for (int i = 0; i < 3000; i++) {
                any |= chat.shown(line) & tags.showOwn() & chat.history(100) > 0;
                nick.tab(names[i & 15], "Steve");
                nick.nametag(names[i & 15], "Steve");
            }
            long before = allocated();
            for (int i = 0; i < N; i++) {
                any |= chat.shown(line) & tags.showOwn() & chat.history(100) > 0;
                nick.tab(names[i & 15], "Steve");
                nick.nametag(names[i & 15], "Steve");
                nick.chat(line, "Steve");
            }
            long bytes = allocated() - before;
            assertEquals(0, bytes, (on ? "on" : "off") + ": " + bytes + " bytes in " + N + " rounds");
            assertTrue(any || !on);
            assertEquals(on ? "§6[VIP] You" : names[0], nick.tab(names[1], "Steve"));
        }
    }
}
