package io.github.clemensjl.hengst.mod.common;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.RestrictionPolicy;
import io.github.clemensjl.hengst.mod.common.hud.modules.ComboModule;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.restrict.Lockable;
import io.github.clemensjl.hengst.mod.common.restrict.ServerRestrictions;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import io.github.clemensjl.hengst.mod.common.ui.LockView;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Instant;
import java.time.ZoneOffset;
import java.util.ArrayList;
import java.util.EnumSet;
import java.util.List;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** Server locks (M4, spec 9) as the core applies them: only ever off, only on the server, never in the profile. */
class HengstCoreLocksTest {
    @TempDir Path dir;
    FakePlatform platform;
    FakeTime time;
    Clock clock = Clock.fixed(Instant.parse("2026-12-06T10:15:30Z"), ZoneOffset.UTC);
    final List<String> warnings = new ArrayList<String>();

    /** The M3 and M4 features a list can lock, as one list for every server under example.net. */
    static final String LIST = "{\"schema\":1,\"servers\":[{\"hosts\":[\"example.net\"],\"deny\":["
            + "\"freelook\",\"reach\",\"hitboxes\",\"combo\",\"cooldowns\",\"hit_color\",\"old_animations\","
            + "\"toggle_sprint\",\"auto_text\",\"fps\",\"waypoints\",\"minimap\"],\"source\":\"https://example.net/rules\",\"checked\":\"2026-12-06\"}]}";

    @BeforeEach void setUp() {
        platform = new FakePlatform(dir);
        platform.inWorld = true;
        platform.worldIdentity = new Object();
        time = new FakeTime();
    }

    HengstCore start() {
        return HengstCore.start(platform, time, clock, ServerRestrictions.parse(LIST, warnings::add));
    }

    static void enable(HengstCore core, String id) {
        core.activeProfile().module(id).setEnabled(true);
        core.applyConfigForTest();
    }

    static int keyIndex(HengstCore core, String id) {
        List<KeySpec> keys = core.keySpecs();
        for (int i = 0; i < keys.size(); i++) {
            if (keys.get(i).id().equals(id)) return i;
        }
        throw new AssertionError("no key " + id);
    }

    void join(HengstCore core, String server) {
        platform.serverAddress = server;
        core.onClientTick();
    }

    @Test void every_lockable_feature_of_the_catalog_goes_off_on_a_listed_server_and_back_on_after_leaving() {
        for (GameVersion v : GameVersion.values()) {
            platform.version = v;
            HengstCore core = start();
            List<Feature> lockable = new ArrayList<Feature>();
            for (Feature f : core.registry().supportedOn(v)) {
                if (Lockable.is(f.id())) {
                    lockable.add(f);
                    core.activeProfile().module(f.id()).setEnabled(true);
                }
            }
            core.activeProfile().module("fps").setEnabled(true);
            core.applyConfigForTest();
            assertTrue(lockable.size() >= 6, v.id() + ": " + lockable.size());
            for (Feature f : lockable) assertTrue(FeatureState.on(f.number()), f.id() + " on " + v.id());

            join(core, "Play.Example.NET:25565");
            for (Feature f : lockable) assertFalse(FeatureState.on(f.number()), f.id() + " locked on " + v.id());
            assertTrue(FeatureState.on(1), "fps is not lockable, the list entry is ignored");

            join(core, null);
            for (Feature f : lockable) assertTrue(FeatureState.on(f.number()), f.id() + " back on " + v.id());
        }
    }

    @Test void a_lock_does_not_survive_a_switch_to_another_server() {
        HengstCore core = start();
        enable(core, "reach");
        join(core, "mc.example.net");
        assertFalse(FeatureState.on(13));
        join(core, "other.org");
        assertTrue(FeatureState.on(13), "server to server: the new server decides");
        join(core, "mc.example.net");
        assertFalse(FeatureState.on(13));
        join(core, "localhost");
        assertTrue(FeatureState.on(13));
    }

    @Test void a_lock_never_switches_anything_on_and_never_touches_the_profile() {
        HengstCore core = start();
        core.activeProfile().module("hit_color").setOption("colour", "blue");
        core.applyConfigForTest();
        join(core, "mc.example.net");
        join(core, null);
        for (Feature f : core.registry().all()) {
            if (f.supports(platform.version())) {
                ModuleConfig c = core.activeProfile().module(f.id());
                boolean expected = f.id().equals("fps") || f.id().equals("cps") || f.id().equals("coordinates")
                        || f.id().equals("keystrokes");
                assertEquals(expected, c.enabled(), f.id());
                assertEquals(expected, FeatureState.on(f.number()), f.id());
            }
        }
        OptionSpec colour = io.github.clemensjl.hengst.mod.common.feature.tweaks.HitColorTweak.COLOUR;
        assertEquals(5, core.activeProfile().module("hit_color").choice(colour), "blue, as set before");
    }

    @Test void the_production_start_uses_the_shipped_list() {
        HengstCore core = HengstCore.start(platform, time);
        enable(core, "reach");
        join(core, "mc.hypixel.net");
        assertFalse(FeatureState.on(13));
        join(core, null);
        assertTrue(FeatureState.on(13));
    }

    @Test void single_player_and_lan_have_no_locks() {
        HengstCore core = start();
        enable(core, "reach");
        join(core, null);
        assertTrue(FeatureState.on(13));
        join(core, "192.168.178.20:51234");
        assertTrue(FeatureState.on(13));
    }

    @Test void a_locked_toggle_sprint_lets_go_and_stays_released_after_leaving() {
        HengstCore core = start();
        enable(core, "toggle_sprint");
        int key = keyIndex(core, "toggle_sprint.sprint");
        core.onFeatureKey(key, true);
        core.onFeatureKey(key, false);
        assertTrue(core.forceSprintKey());
        join(core, "mc.example.net");
        assertFalse(core.forceSprintKey());
        core.onFeatureKey(key, true);
        core.onFeatureKey(key, false);
        assertFalse(core.forceSprintKey(), "the key does nothing while locked");
        join(core, null);
        assertFalse(core.forceSprintKey(), "the lock dropped the toggle; the player toggles again");
    }

    @Test void a_lock_ends_a_combo_and_a_freelook() {
        HengstCore core = start();
        enable(core, "combo");
        enable(core, "freelook");
        ComboModule combo = (ComboModule) core.registry().byId("combo");
        core.onAttack(7);
        core.onClientTick();
        assertEquals("Combo: 1", combo.text());
        int look = keyIndex(core, "freelook.hold");
        core.onFeatureKey(look, true);
        core.onClientTick();
        assertTrue(core.freelookTweak().decoupled());
        join(core, "mc.example.net");
        assertFalse(core.freelookTweak().decoupled());
        join(core, null);
        core.onClientTick();
        assertEquals("", combo.text(), "the combo was ended by the lock");
        assertFalse(core.freelookTweak().decoupled(), "still held, but the press before the lock no longer counts");
        core.onFeatureKey(look, false);
    }

    /** Records the gate notifications; on every version, not lockable (a test policy locks it). */
    static final class Probe extends Feature {
        final List<Boolean> calls = new ArrayList<Boolean>();

        Probe() {
            super("probe", 63, FeatureGroup.HUD, EnumSet.allOf(GameVersion.class));
        }

        @Override public void onGateChanged(boolean active) {
            calls.add(active);
        }
    }

    @Test void on_gate_changed_tells_a_feature_every_flip_of_its_state_and_nothing_else() {
        RestrictionPolicy lockOnServer = (f, server) -> "locked.example".equals(server);
        HengstCore core = HengstCore.start(platform, time, clock, lockOnServer);
        Probe probe = new Probe();
        core.registerForTest(probe);
        assertTrue(probe.calls.isEmpty(), "off from the start: no flip");
        enable(core, "probe");
        core.applyConfigForTest();
        join(core, "other.example");
        assertEquals(java.util.Arrays.asList(true), probe.calls, "on once; passes without a flip stay silent");
        join(core, "locked.example");
        join(core, null);
        core.activeProfile().module("probe").setEnabled(false);
        core.applyConfigForTest();
        assertEquals(java.util.Arrays.asList(true, false, true, false), probe.calls);
    }

    @Test void a_throwing_gate_notification_is_logged_and_stops_nothing() {
        RestrictionPolicy lockOnServer = (f, server) -> "locked.example".equals(server);
        HengstCore core = HengstCore.start(platform, time, clock, lockOnServer);
        core.registerForTest(new Feature("thrower", 62, FeatureGroup.HUD, EnumSet.allOf(GameVersion.class)) {
            @Override public void onGateChanged(boolean active) {
                throw new IllegalStateException("boom");
            }
        });
        Probe probe = new Probe();
        core.registerForTest(probe);
        core.activeProfile().module("thrower").setEnabled(true);
        enable(core, "probe");
        join(core, "locked.example");
        assertEquals(java.util.Arrays.asList(true, false), probe.calls);
        assertTrue(platform.warnings.stream().anyMatch(w -> w.contains("thrower")), platform.warnings.toString());
    }

    @Test void own_locks_apply_only_on_their_server_are_saved_and_cannot_lift_a_list_lock() throws Exception {
        HengstCore core = start();
        enable(core, "hitboxes");
        enable(core, "reach");
        LockView view = core.lockView();
        assertNull(view.server(), "outside a server there is nothing to lock");
        assertThrows(IllegalStateException.class, () -> view.setOwnLocked(core.registry().byId("hitboxes"), true));

        join(core, "Own.Server.org:25565");
        assertEquals("own.server.org", view.server());
        Feature hitboxes = core.registry().byId("hitboxes");
        assertTrue(view.lockable(hitboxes));
        assertFalse(view.lockable(core.registry().byId("fps")));
        assertThrows(IllegalArgumentException.class, () -> view.setOwnLocked(core.registry().byId("fps"), true));
        view.setOwnLocked(hitboxes, true);
        assertTrue(view.ownLocked(hitboxes));
        core.applyConfigForTest(); // what closing the settings does
        assertFalse(FeatureState.on(36));
        assertTrue(FeatureState.on(13));
        join(core, "sub.own.server.org");
        assertTrue(FeatureState.on(36), "own locks have no subdomain rule");
        join(core, null);
        assertTrue(FeatureState.on(36));

        join(core, "mc.example.net");
        Feature reach = core.registry().byId("reach");
        assertTrue(view.listLocked(reach));
        view.setOwnLocked(reach, false);
        core.applyConfigForTest();
        assertFalse(FeatureState.on(13), "the shipped list is binding");

        core.shutdown();
        String json = new String(Files.readAllBytes(dir.resolve("hengst").resolve("settings.json")), StandardCharsets.UTF_8);
        assertTrue(json.contains("\"own.server.org\""), json);

        platform.serverAddress = null;
        HengstCore again = start();
        again.activeProfile().module("hitboxes").setEnabled(true);
        again.applyConfigForTest();
        join(again, "own.server.org");
        assertFalse(FeatureState.on(36), "the own lock was read back");
    }

    @Test void a_damaged_own_lock_entry_in_settings_json_is_skipped_with_a_warning() throws Exception {
        Path settings = dir.resolve("hengst").resolve("settings.json");
        Files.createDirectories(settings.getParent());
        Files.write(settings, ("{\"schema\":1,\"activeProfile\":\"default\",\"serverLocks\":"
                + "{\"own.example\":[\"hitboxes\",\"fps\"],\"Bad Host\":[\"reach\"]}}").getBytes(StandardCharsets.UTF_8));
        HengstCore core = start();
        enable(core, "hitboxes");
        enable(core, "fps");
        join(core, "own.example");
        assertFalse(FeatureState.on(36));
        assertTrue(FeatureState.on(1), "fps is not lockable, not even by the player's own entry");
        assertFalse(platform.warnings.isEmpty());
    }

    /**
     * A transfer packet (1.20.5 and later) connects to a new host but keeps the server entry, so the typed address
     * stays. The lock follows the typed address OR the host actually connected to.
     */
    @Test void a_transfer_to_a_listed_host_locks_although_the_typed_address_stays() {
        HengstCore core = start();
        enable(core, "reach");
        platform.serverTarget = "other.org";
        join(core, "other.org");
        assertTrue(FeatureState.on(13));
        platform.serverTarget = "mc.example.net";
        core.onClientTick();
        assertFalse(FeatureState.on(13), "the transfer alone changes the decision");
        Feature reach = core.registry().byId("reach");
        assertTrue(core.lockView().listLocked(reach), "the settings show the lock too");
        assertEquals("other.org", core.lockView().server(), "own locks stay keyed by the typed address");
        platform.serverTarget = null;
        join(core, null);
        assertTrue(FeatureState.on(13), "leaving ends it");
    }

    @Test void a_transfer_away_from_a_listed_typed_address_keeps_the_lock() {
        HengstCore core = start();
        enable(core, "reach");
        platform.serverTarget = "mc.example.net";
        join(core, "mc.example.net");
        assertFalse(FeatureState.on(13));
        platform.serverTarget = "other.org";
        core.onClientTick();
        assertFalse(FeatureState.on(13), "the typed address still matches the list");
    }

    @Test void an_own_lock_also_follows_a_transfer() {
        HengstCore core = start();
        enable(core, "hitboxes");
        platform.serverTarget = "own.server.org";
        join(core, "own.server.org");
        core.lockView().setOwnLocked(core.registry().byId("hitboxes"), true);
        core.applyConfigForTest();
        assertFalse(FeatureState.on(36));
        join(core, "lobby.other.org");
        assertFalse(FeatureState.on(36), "typed elsewhere, connected to the own locked host");
    }

    /** Fail closed: a failure while the state for a server is decided locks every lockable feature until leaving. */
    @Test void a_failure_deciding_the_locks_on_a_server_locks_every_lockable_feature_until_leaving() {
        RestrictionPolicy broken = (f, server) -> {
            if (server != null) throw new IllegalStateException("broken list");
            return false;
        };
        HengstCore core = HengstCore.start(platform, time, clock, broken);
        enable(core, "reach");
        enable(core, "fps");
        assertTrue(FeatureState.on(13));
        join(core, "any.example");
        assertFalse(FeatureState.on(13), "lockable: off while the decision failed");
        assertTrue(FeatureState.on(1), "not lockable: unchanged");
        assertTrue(platform.warnings.stream().anyMatch(w -> w.contains("feature state")), platform.warnings.toString());
        core.applyConfigForTest();
        assertFalse(FeatureState.on(13), "still failing on the same server: still off");
        join(core, null);
        assertTrue(FeatureState.on(13), "left: decided normally again");
    }
}
