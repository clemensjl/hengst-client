package io.github.clemensjl.hengst.mod.common.chat;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.restrict.Lockable;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.Test;

/** 35 nametag options and 47 nick hider: only the player's own display changes. */
class NameTweaksTest {
    final Profile profile = new Profile();
    final NametagTweak tags = new NametagTweak();
    final NickHiderTweak nick = new NickHiderTweak();

    @AfterEach void tearDown() {
        profile.module("nametags").setEnabled(false);
        profile.module("nick_hider").setEnabled(false);
        M6Support.publish(tags, profile);
        M6Support.publish(nick, profile);
    }

    ModuleConfig on(String id) {
        ModuleConfig c = profile.module(id);
        c.setEnabled(true);
        return c;
    }

    @Test void identities() {
        assertEquals("nametags", tags.id());
        assertEquals(35, tags.number());
        assertEquals(FeatureGroup.VISUAL, tags.group());
        assertEquals("nick_hider", nick.id());
        assertEquals(47, nick.number());
        assertEquals(FeatureGroup.VISUAL, nick.group());
        for (GameVersion v : GameVersion.values()) assertTrue(tags.supports(v) && nick.supports(v));
        assertFalse(Lockable.is("nametags"), "own display only: nothing to lock");
        assertFalse(Lockable.is("nick_hider"));
    }

    @Test void the_own_nametag_shows_only_while_on() {
        assertFalse(tags.showOwn());
        on("nametags");
        M6Support.publish(tags, profile);
        assertTrue(tags.showOwn());
        profile.module("nametags").setOption("own", false);
        M6Support.publish(tags, profile);
        assertFalse(tags.showOwn());
    }

    @Test void the_nick_replaces_the_own_name_where_switched_on() {
        on("nick_hider");
        M6Support.publish(nick, profile);
        assertEquals("<You> hi", nick.chat("<Steve> hi", "Steve"));
        assertEquals("You", nick.tab("Steve", "Steve"));
        assertEquals("You", nick.nametag("Steve", "Steve"));
        profile.module("nick_hider").setOption("nick", "Ghost");
        profile.module("nick_hider").setOption("tab", false);
        M6Support.publish(nick, profile);
        assertEquals("<Ghost> hi", nick.chat("<Steve> hi", "Steve"));
        assertEquals("Steve", nick.tab("Steve", "Steve"));
    }

    @Test void off_or_without_a_name_nothing_changes_and_nothing_is_built() {
        String s = "<Steve> hi";
        assertSame(s, nick.chat(s, "Steve"));
        on("nick_hider");
        M6Support.publish(nick, profile);
        assertSame(s, nick.chat(s, null));
        assertSame(s, nick.chat(s, "Alex"));
        assertNull(nick.chat(null, "Steve"));
    }

    @Test void the_nick_is_cleaned_and_bounded() {
        on("nick_hider").setOption("nick", "§k§cEvil\u0000Nick_That_Is_Far_Too_Long");
        M6Support.publish(nick, profile);
        assertEquals("EvilNick_That_Is", nick.nick());
        assertEquals(16, nick.nick().length());
        profile.module("nick_hider").setOption("nick", "§§  ");
        M6Support.publish(nick, profile);
        assertEquals("You", nick.nick(), "an empty nick falls back to the default");
        assertEquals("<You> hi", nick.chat("<Steve> hi", "Steve"));
    }

    @Test void the_nick_text_option_is_bounded_to_sixteen() {
        for (OptionSpec o : nick.options()) {
            if (o.key().equals("nick")) {
                assertEquals(OptionSpec.Kind.TEXT, o.kind());
                assertEquals(16, o.maxLength());
                return;
            }
        }
        throw new AssertionError("no nick option");
    }

    // ---- M6 security review ----

    @Test void the_nick_loses_invisible_and_direction_characters() {
        on("nick_hider").setOption("nick", "‮Gh​ost﻿");
        M6Support.publish(nick, profile);
        assertEquals("Ghost", nick.nick());
    }

    @Test void the_own_name_is_found_in_any_case_and_through_formatting_codes() {
        on("nick_hider").setOption("nick", "Ghost");
        M6Support.publish(nick, profile);
        assertEquals("<Ghost> hi Ghost", nick.chat("<sTeVe> hi S§ct§de§ev§fe", "Steve").replaceAll("§.", ""));
        assertEquals("§aGhost", nick.tab("§aSTEVE", "Steve"));
        assertEquals("Ghost", nick.nametag("steve", "Steve"));
    }

    // ---- cache of the per-frame places (tab list, nametag) ----

    @Test void an_equal_name_built_anew_is_answered_from_the_cache() {
        on("nick_hider");
        M6Support.publish(nick, profile);
        String first = nick.tab(new String("[VIP] Steve"), "Steve");
        assertEquals("[VIP] You", first);
        assertSame(first, nick.tab(new String("[VIP] Steve"), new String("Steve")), "compared by content");
        String tag = nick.nametag(new String("Steve"), "Steve");
        assertSame(tag, nick.nametag(new String("Steve"), "Steve"));
    }

    @Test void a_changed_input_account_or_nick_never_gets_a_stale_answer() {
        on("nick_hider");
        M6Support.publish(nick, profile);
        assertEquals("You", nick.tab("Steve", "Steve"));
        assertEquals("[MVP] You", nick.tab("[MVP] Steve", "Steve"));
        assertEquals("Steve", nick.tab("Steve", "Alex"), "another account: nothing to replace");
        assertEquals("You", nick.tab("Steve", "Steve"));
        profile.module("nick_hider").setOption("nick", "Ghost");
        M6Support.publish(nick, profile);
        assertEquals("Ghost", nick.tab("Steve", "Steve"));
        assertEquals("Ghost", nick.nametag("Steve", "Steve"));
        assertEquals("Ghost", nick.tab("Steve", "Steve", (s, name, with) -> s.replace(name, with)), "own replacer");
        assertEquals(null, nick.tab(null, "Steve"));
    }

    @Test void switching_off_or_a_lock_empties_the_cache() {
        on("nick_hider");
        M6Support.publish(nick, profile);
        nick.tab("Steve", "Steve");
        nick.nametag("Steve", "Steve");
        assertTrue(nick.holdsAName());
        nick.onGateChanged(false);
        assertFalse(nick.holdsAName(), "switched off or locked: no real name kept");
        nick.tab("Steve", "Steve");
        M6Support.publish(nick, profile);
        assertFalse(nick.holdsAName(), "a configuration pass empties it too");
    }
}
