package io.github.clemensjl.hengst.mod.common.ui;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.I18n;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.config.ProfileStore;
import io.github.clemensjl.hengst.mod.common.config.Settings;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureRegistry;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.FreelookTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ZoomTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Instant;
import java.time.ZoneOffset;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** Spec 9.2 in the settings: a locked feature is greyed with its reason; on a server the player can lock more. */
class SettingsLocksTest {
    @TempDir Path dir;
    final FreelookTweak freelook = new FreelookTweak();
    final ZoomTweak zoom = new ZoomTweak();
    SettingsModel model;
    final List<String> changes = new ArrayList<String>();

    /** A server with freelook on its list; the player may add own locks for lockable features. */
    class FakeLocks implements LockView {
        String server = "mc.example.net";
        final Set<String> own = new HashSet<String>();

        @Override public String server() { return server; }
        @Override public boolean lockable(Feature f) { return f == freelook; }
        @Override public boolean listLocked(Feature f) { return server != null && f == freelook && own.isEmpty(); }
        @Override public boolean ownLocked(Feature f) { return server != null && own.contains(f.id()); }
        @Override public void setOwnLocked(Feature f, boolean locked) {
            changes.add(f.id() + "=" + locked);
            if (locked) own.add(f.id()); else own.remove(f.id());
        }
    }

    FakeLocks locks;

    @BeforeEach void setUp() {
        FeatureRegistry reg = new FeatureRegistry();
        reg.register(zoom);
        reg.register(freelook);
        ProfileStore store = new ProfileStore(dir, Clock.fixed(Instant.parse("2026-12-06T10:15:30Z"), ZoneOffset.UTC), s -> {});
        Profile[] active = {new Profile()};
        model = new SettingsModel(reg, GameVersion.V1_21_11, store, new Settings(), () -> active[0],
                name -> {}, () -> {}, () -> {}, () -> {}, s -> {});
        locks = new FakeLocks();
    }

    @Test void without_a_lock_view_nothing_is_locked() {
        assertNull(model.lockReason(freelook));
        assertFalse(model.canLockHere(freelook));
    }

    @Test void the_model_names_the_server_of_a_lock_and_offers_own_locks_only_for_lockable_features() {
        model.setLocks(locks);
        assertEquals("mc.example.net", model.lockReason(freelook));
        assertNull(model.lockReason(zoom));
        assertTrue(model.canLockHere(freelook));
        assertFalse(model.canLockHere(zoom));
        locks.server = null;
        assertNull(model.lockReason(freelook), "no server, no lock");
        assertFalse(model.canLockHere(freelook));
    }

    @Test void an_own_lock_goes_to_the_lock_view_and_a_failure_is_logged_not_thrown() {
        model.setLocks(locks);
        model.setOwnLocked(freelook, true);
        assertTrue(model.ownLocked(freelook));
        assertEquals("mc.example.net", model.lockReason(freelook));
        model.setOwnLocked(freelook, false);
        assertEquals(java.util.Arrays.asList("freelook=true", "freelook=false"), changes);
        model.setLocks(new FakeLocks() {
            @Override public void setOwnLocked(Feature f, boolean locked) {
                throw new IllegalStateException("left the server");
            }
        });
        model.setOwnLocked(freelook, true); // must not throw into the screen
        assertEquals(SettingsModel.KEY_SAVE_FAILED, model.failureKey());
    }

    @Test void the_screen_greys_a_locked_feature_and_shows_the_reason_and_the_own_switch() {
        model.setLocks(locks);
        model.select("freelook");
        Object[][] texts = {{"hengst.lock.reason", "Locked on this server: %s"}, {"hengst.lock.own", "Off on this server"},
            {"hengst.feature.freelook", "Freelook"}, {"hengst.feature.zoom", "Zoom"}};
        java.util.Map<String, Object> m = new java.util.HashMap<String, Object>();
        for (Object[] t : texts) m.put((String) t[0], t[1]);
        SettingsScreen screen = new SettingsScreen(model, I18n.of(m, new java.util.HashMap<String, Object>()), () -> {});
        FakeCanvas canvas = new FakeCanvas();
        screen.render(canvas, 0, 0, 0f);
        assertTrue(find(canvas, "Locked on this server:") != null && find(canvas, "mc.example.net") != null,
                "the reason, wrapped, with the host: " + canvas.calls);
        String row = find(canvas, "Freelook");
        assertTrue(row != null && row.contains("ffaaaaaa"), "greyed: " + row);
        assertFalse(find(canvas, "Zoom").contains("ffaaaaaa"), "not locked: normal text");
        assertTrue(find(canvas, "Off on this server") != null, "the own switch of a lockable feature on a server");
    }

    @Test void a_long_host_is_shortened_for_the_display_only() {
        StringBuilder label = new StringBuilder();
        for (int i = 0; i < 63; i++) label.append('a');
        String host = label + "." + label + "." + label + "." + label.substring(0, 61);
        locks.server = host;
        model.setLocks(locks);
        model.select("freelook");
        java.util.Map<String, Object> m = new java.util.HashMap<String, Object>();
        m.put("hengst.lock.reason", "Locked on this server: %s");
        SettingsScreen screen = new SettingsScreen(model, I18n.of(m, new java.util.HashMap<String, Object>()), () -> {});
        FakeCanvas canvas = new FakeCanvas();
        screen.render(canvas, 0, 0, 0f);
        boolean shortened = false;
        for (String call : canvas.calls) {
            if (!call.startsWith("text ")) continue;
            String[] parts = call.split(" ");
            String text = call.substring(5, call.length() - (parts[parts.length - 4].length()
                    + parts[parts.length - 3].length() + parts[parts.length - 2].length()
                    + parts[parts.length - 1].length() + 4));
            int x = Integer.parseInt(parts[parts.length - 4]);
            assertTrue(x + canvas.textWidth(text) <= canvas.width(), "inside the screen: " + call);
            shortened |= text.contains("..") && text.startsWith("aaa");
        }
        assertTrue(shortened, "the host is shown shortened: " + canvas.calls);
        assertEquals(host, model.lockReason(freelook), "the full host stays");
    }

    private static String find(FakeCanvas canvas, String text) {
        for (String call : canvas.calls) {
            if (call.startsWith("text " + text + " ")) return call;
        }
        return null;
    }
}
