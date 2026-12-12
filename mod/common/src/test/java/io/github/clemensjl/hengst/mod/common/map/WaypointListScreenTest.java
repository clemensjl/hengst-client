package io.github.clemensjl.hengst.mod.common.map;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.RestrictionPolicy;
import io.github.clemensjl.hengst.mod.common.files.IoWorker;
import io.github.clemensjl.hengst.mod.common.platform.UiKey;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import java.nio.file.Path;
import java.time.Clock;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** M8 44: the list screen removes only after a second click, renames through the cleaning, shows no coordinates. */
class WaypointListScreenTest {
    @TempDir Path config;
    final Profile profile = new Profile();
    final WaypointsFeature wp = new WaypointsFeature();
    boolean closed;

    @BeforeEach void setUp() {
        FakePlatform game = new FakePlatform(config);
        game.inWorld = true;
        game.worldIdentity = new Object();
        game.serverAddress = "mc.example.net";
        game.playerX = 1234;
        game.playerZ = -5678;
        wp.setStore(new WaypointStore(config, IoWorker.direct(), Clock.systemUTC()));
        profile.module("waypoints").setEnabled(true);
        WaypointsFeatureTest.publish(wp, profile, RestrictionPolicy.NONE);
        wp.tick(game);
        wp.onKey(0, true, 0);
        wp.onKey(0, true, 0);
    }

    @AfterEach void tearDown() {
        profile.module("waypoints").setEnabled(false);
        WaypointsFeatureTest.publish(wp, profile, RestrictionPolicy.NONE);
    }

    static int[] button(FakeCanvas c, String label) {
        for (String s : c.calls) {
            if (s.startsWith("text " + label + " ")) {
                String[] f = s.split(" ");
                return new int[] {Integer.parseInt(f[f.length - 4]), Integer.parseInt(f[f.length - 3])};
            }
        }
        throw new AssertionError("no " + label + " in " + c.calls);
    }

    @Test void remove_needs_a_second_click_and_coordinates_are_not_shown() {
        WaypointListScreen s = new WaypointListScreen(wp, k -> k, () -> closed = true);
        FakeCanvas c = new FakeCanvas();
        s.render(c, 0, 0, 0f);
        String all = String.join("\n", c.calls);
        assertTrue(all.contains("Waypoint 1") && all.contains("Waypoint 2"), all);
        assertFalse(all.contains("1234") || all.contains("5678"), all);
        int[] at = button(c, "hengst.waypoints.remove");
        s.mouseClicked(at[0] + 1, at[1] + 1, 0);
        assertEquals(2, wp.points().size(), "the first click only asks");
        c = new FakeCanvas();
        s.render(c, 0, 0, 0f);
        at = button(c, "hengst.waypoints.sure");
        s.mouseClicked(at[0] + 1, at[1] + 1, 0);
        assertEquals(1, wp.points().size());
        assertTrue(s.keyPressed(UiKey.ESCAPE, false, false));
        assertTrue(closed);
    }

    @Test void a_rename_is_cleaned() {
        WaypointListScreen s = new WaypointListScreen(wp, k -> k, () -> { });
        FakeCanvas c = new FakeCanvas();
        s.render(c, 0, 0, 0f);
        int[] at = button(c, "hengst.waypoints.rename");
        s.mouseClicked(at[0] + 1, at[1] + 1, 0);
        for (int i = 0; i < 12; i++) s.keyPressed(UiKey.BACKSPACE, false, false);
        for (char ch : "  Base​  ".toCharArray()) s.charTyped(ch);
        s.keyPressed(UiKey.ENTER, false, false);
        assertEquals("Base", wp.points().get(0).name());
    }
}
