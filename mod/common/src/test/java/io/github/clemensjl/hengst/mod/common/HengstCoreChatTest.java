package io.github.clemensjl.hengst.mod.common;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.chat.AutoGgTriggers;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.UiKey;
import io.github.clemensjl.hengst.mod.common.restrict.ServerRestrictions;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Instant;
import java.time.ZoneOffset;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Set;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** M6 as the adapters use it: chat lines from the server, the auto-text keys, typed characters on a screen. */
class HengstCoreChatTest {
    static final String LIST = "{\"schema\":1,\"servers\":[{\"hosts\":[\"locked.net\"],\"deny\":[\"auto_text\"],"
            + "\"source\":\"https://locked.net/rules\",\"checked\":\"2026-12-06\"}]}";
    static final String TRIGGERS = "{\"schema\":1,\"servers\":[{\"hosts\":[\"example.net\",\"locked.net\"],"
            + "\"triggers\":[\"1st Killer - \"]}]}";

    @TempDir Path dir;
    FakePlatform platform;
    FakeTime time;
    Clock clock = Clock.fixed(Instant.parse("2026-12-06T10:15:30Z"), ZoneOffset.UTC);
    final List<String> warnings = new ArrayList<String>();
    HengstCore core;

    @BeforeEach void setUp() {
        platform = new FakePlatform(dir);
        platform.inWorld = true;
        platform.worldIdentity = new Object();
        time = new FakeTime();
        time.now = 100_000_000_000L;
        core = HengstCore.start(platform, time, clock, ServerRestrictions.parse(LIST, warnings::add));
        core.autoText().setTriggers(AutoGgTriggers.parse(TRIGGERS, warnings::add));
        assertTrue(warnings.isEmpty(), warnings.toString());
    }

    void enable(String id) {
        core.activeProfile().module(id).setEnabled(true);
        core.applyConfigForTest();
    }

    void join(String server) {
        platform.serverAddress = server;
        core.onClientTick();
    }

    int keyIndex(String id) {
        List<KeySpec> keys = core.keySpecs();
        for (int i = 0; i < keys.size(); i++) {
            if (keys.get(i).id().equals(id)) return i;
        }
        throw new AssertionError("no key " + id);
    }

    @Test void the_catalog_lists_the_m6_features_in_number_order_on_every_version() {
        int last = 0;
        int found = 0;
        for (Feature f : FeatureCatalog.create()) {
            assertTrue(f.number() > last, f.id());
            last = f.number();
            if (f.number() == 35 || f.number() == 42 || f.number() == 46 || f.number() == 47) {
                found++;
                for (GameVersion v : GameVersion.values()) assertTrue(f.supports(v), f.id() + " on " + v.id());
            }
        }
        assertEquals(4, found);
    }

    @Test void the_m6_features_come_from_the_registry_and_are_off_on_first_start() {
        assertSame(core.registry().byId("chat"), core.chatTweak());
        assertSame(core.registry().byId("auto_text"), core.autoText());
        assertSame(core.registry().byId("nametags"), core.nametagTweak());
        assertSame(core.registry().byId("nick_hider"), core.nickHider());
        for (String id : new String[] {"chat", "auto_text", "nametags", "nick_hider"}) {
            assertFalse(core.activeProfile().module(id).enabled(), id);
        }
        assertEquals(100, core.chatTweak().history(100));
    }

    @Test void the_auto_text_keys_are_registered_on_every_version() {
        for (GameVersion v : GameVersion.values()) {
            List<String> ids = new ArrayList<String>();
            for (KeySpec k : FeatureCatalog.keys(v)) {
                if (k.id().startsWith("auto_text.")) ids.add(k.id());
            }
            assertEquals(Arrays.asList("auto_text.1", "auto_text.2", "auto_text.3"), ids, v.id());
        }
    }

    @Test void m6_names_options_and_hints_are_in_both_languages() throws Exception {
        for (String code : new String[] {"en_us", "de_de"}) {
            Set<String> keys = I18nTest.langKeys(code);
            for (String k : new String[] {"hengst.feature.chat", "hengst.option.chat.timestamps",
                    "hengst.option.chat.seconds", "hengst.option.chat.stack", "hengst.option.chat.search",
                    "hengst.option.chat.history", "hengst.chat.search", "hengst.feature.auto_text",
                    "hengst.option.auto_text.autogg", "hengst.option.auto_text.autogg_text",
                    "hengst.option.auto_text.text_1", "hengst.option.auto_text.text_2",
                    "hengst.option.auto_text.text_3", "hengst.hint.auto_text", "hengst.feature.nametags",
                    "hengst.option.nametags.own", "hengst.feature.nick_hider", "hengst.option.nick_hider.nick",
                    "hengst.option.nick_hider.chat", "hengst.option.nick_hider.tab",
                    "hengst.option.nick_hider.nametag", "hengst.search"}) {
                assertTrue(keys.contains(k), code + ": " + k);
            }
        }
    }

    @Test void a_key_sends_the_players_text_through_the_platform() {
        core.activeProfile().module("auto_text").setOption("text_1", "hello");
        enable("auto_text");
        core.onFeatureKey(keyIndex("auto_text.1"), true);
        core.onFeatureKey(keyIndex("auto_text.1"), false);
        core.onFeatureKey(keyIndex("auto_text.1"), true);
        assertEquals(Arrays.asList("hello"), platform.sentChat, "the second press is inside 3 s");
        time.advanceMillis(3000);
        core.onFeatureKey(keyIndex("auto_text.1"), false);
        core.onFeatureKey(keyIndex("auto_text.1"), true);
        assertEquals(Arrays.asList("hello", "hello"), platform.sentChat);
    }

    @Test void autogg_uses_the_server_the_core_knows() {
        core.activeProfile().module("auto_text").setOption("autogg", true);
        enable("auto_text");
        core.onServerChat("1st Killer - Alex");
        assertTrue(platform.sentChat.isEmpty(), "single player");
        join("mc.example.net");
        core.onServerChat("1st Killer - Alex");
        assertEquals(Arrays.asList("gg"), platform.sentChat);
    }

    @Test void a_server_lock_stops_auto_text() {
        core.activeProfile().module("auto_text").setOption("autogg", true);
        core.activeProfile().module("auto_text").setOption("text_1", "hello");
        enable("auto_text");
        join("play.locked.net");
        core.onServerChat("1st Killer - Alex");
        core.onFeatureKey(keyIndex("auto_text.1"), true);
        assertTrue(platform.sentChat.isEmpty(), platform.sentChat.toString());
        assertTrue(core.activeProfile().module("auto_text").enabled(), "the lock never touches the profile");
    }

    @Test void a_throwing_platform_is_logged_once_and_stops_nothing() {
        core.activeProfile().module("auto_text").setOption("autogg", true);
        enable("auto_text");
        join("example.net");
        platform.sendChatFailure = new IllegalStateException("no connection");
        core.onServerChat("1st Killer - Alex");
        time.advanceMillis(20_000);
        core.onServerChat("1st Killer - Alex");
        assertEquals(1, countWarnings("chat"), platform.warnings.toString());
    }

    @Test void chat_lines_are_ignored_while_auto_text_is_off_and_null_is_fine() {
        join("example.net");
        core.onServerChat("1st Killer - Alex");
        core.onServerChat(null);
        assertTrue(platform.sentChat.isEmpty());
    }

    @Test void typed_characters_reach_the_settings_screen_through_the_fence() {
        FakeCanvas canvas = new FakeCanvas();
        core.onOpenSettingsKey();
        platform.openedScreen.render(canvas, 0, 0, 0f);
        assertFalse(platform.openedScreen.charTyped('x'), "no field focused");
        platform.openedScreen.keyPressed(UiKey.HOME, false, false);
        platform.openedScreen.keyPressed(UiKey.ESCAPE, false, false);
    }

    // ---- M6 security review: the server check comes before a key ----

    @Test void a_key_in_the_first_tick_after_switching_to_a_locked_host_sends_nothing() {
        core.activeProfile().module("auto_text").setOption("text_1", "hello");
        enable("auto_text");
        join("mc.example.net");
        // The adapters evaluate the keys before the core's tick: the switch is not seen by a tick yet.
        platform.serverAddress = "play.locked.net";
        core.onFeatureKey(keyIndex("auto_text.1"), true);
        assertTrue(platform.sentChat.isEmpty(), platform.sentChat.toString());
        core.onClientTick();
        core.onFeatureKey(keyIndex("auto_text.1"), false);
        core.onFeatureKey(keyIndex("auto_text.1"), true);
        assertTrue(platform.sentChat.isEmpty(), platform.sentChat.toString());
    }

    @Test void the_rate_limit_holds_across_a_server_switch() {
        core.activeProfile().module("auto_text").setOption("text_1", "hello");
        enable("auto_text");
        join("mc.example.net");
        core.onFeatureKey(keyIndex("auto_text.1"), true);
        core.onFeatureKey(keyIndex("auto_text.1"), false);
        join("other.example.org");
        core.onFeatureKey(keyIndex("auto_text.1"), true);
        core.onFeatureKey(keyIndex("auto_text.1"), false);
        assertEquals(Arrays.asList("hello"), platform.sentChat, "a new server does not restart the 3 s");
        time.advanceMillis(3000);
        core.onFeatureKey(keyIndex("auto_text.1"), true);
        assertEquals(Arrays.asList("hello", "hello"), platform.sentChat);
    }

    int countWarnings(String part) {
        int n = 0;
        for (String w : platform.warnings) {
            if (w.contains(part)) n++;
        }
        return n;
    }
}
