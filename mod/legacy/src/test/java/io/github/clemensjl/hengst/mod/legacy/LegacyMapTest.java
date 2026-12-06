package io.github.clemensjl.hengst.mod.legacy;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.map.WaypointCodec;
import io.github.clemensjl.hengst.mod.common.platform.MapView;
import java.io.File;
import org.junit.jupiter.api.Test;

/** M8 on 1.8.9: the surface column, dimension ids, the screenshot folder, the camera of a frame, the marker FOV. */
class LegacyMapTest {
    @Test
    void the_column_is_the_top_block_with_a_map_colour_never_deeper_than_a_few_blocks() {
        // the height map holds the first free block above the top
        assertEquals(MapView.pack(70, 0x7FB238), LegacyMap.surface(71, y -> y == 70 ? 0x7FB238 : 0x707070));
        assertEquals(MapView.pack(68, 0x707070), LegacyMap.surface(71, y -> y >= 69 ? 0 : 0x707070));
        assertEquals(MapView.UNLOADED, LegacyMap.surface(71, y -> 0));
        assertEquals(MapView.UNLOADED, LegacyMap.surface(0, y -> 0x7FB238), "an empty column");
    }

    @Test
    void dimensions_get_the_ids_of_the_new_versions_and_pass_the_waypoint_check() {
        assertEquals("minecraft:overworld", LegacyMap.dimensionId(0));
        assertEquals("minecraft:the_nether", LegacyMap.dimensionId(-1));
        assertEquals("minecraft:the_end", LegacyMap.dimensionId(1));
        assertEquals("legacy:dim_7", LegacyMap.dimensionId(7));
        assertEquals("legacy:dim_-3", LegacyMap.dimensionId(-3));
        for (int t : new int[] {-1, 0, 1, 7, -3, Integer.MIN_VALUE}) {
            assertEquals(LegacyMap.dimensionId(t), WaypointCodec.dimension(LegacyMap.dimensionId(t)));
        }
    }

    @Test
    void the_screenshot_folder_is_the_games_own_below_the_instance() {
        File game = new File("instance");
        assertEquals(game.toPath().resolve("screenshots"), LegacyPlatform.screenshotsDir(game));
        assertNull(LegacyPlatform.screenshotsDir(null));
    }

    @Test
    void the_camera_is_between_the_last_two_ticks() {
        assertEquals(10.5, LegacyMap.lerp(10.0, 11.0, 0.5f), 1e-9);
        assertEquals(11.0, LegacyMap.lerp(10.0, 11.0, 1f), 1e-9);
    }

    @Test
    void every_view_of_the_game_has_a_camera_the_markers_can_follow() {
        assertFalse(LegacyMap.detached(0));
        assertFalse(LegacyMap.detached(1), "third person from behind (also freelook)");
        assertFalse(LegacyMap.detached(2), "third person from the front");
        assertTrue(LegacyMap.detached(3), "a view the game does not have");
        assertTrue(LegacyMap.detached(-1));
    }

    @Test
    void the_front_view_looks_back_at_the_player() {
        assertEquals(30f, LegacyMap.viewYaw(30f, 0));
        assertEquals(30f, LegacyMap.viewYaw(30f, 1));
        assertEquals(210f, LegacyMap.viewYaw(30f, 2));
        assertEquals(20f, LegacyMap.viewPitch(20f, 1));
        assertEquals(-20f, LegacyMap.viewPitch(20f, 2));
    }

    @Test
    void in_third_person_the_camera_is_where_the_game_put_it() {
        // first person: the eyes; third person: the feet plus the offset the game's Camera.update unprojected
        // from the frame's own view (distance, wall clipping and freelook included)
        assertEquals(65.62, LegacyMap.cameraCoord(64.0, 1.62, 3.5, 0), 1e-9);
        assertEquals(67.5, LegacyMap.cameraCoord(64.0, 1.62, 3.5, 1), 1e-9);
        assertEquals(60.5, LegacyMap.cameraCoord(64.0, 1.62, -3.5, 2), 1e-9);
    }

    @Test
    void only_the_nether_is_mapped_at_the_players_level() {
        assertTrue(LegacyMap.ceiling(-1));
        assertFalse(LegacyMap.ceiling(0), "the overworld never gets a cave view");
        assertFalse(LegacyMap.ceiling(1));
        assertFalse(LegacyMap.ceiling(7));
        // roof 120 to 127, a cave from 60 to 119, floor at 59 and below
        java.util.function.IntUnaryOperator nether = y -> y >= 120 && y <= 127 ? 0x700200 : y <= 59 ? 0xFF0000 : 0;
        assertEquals(MapView.pack(127, 0x700200), LegacyMap.column(false, 128, 60, nether), "the top, as before");
        assertEquals(MapView.pack(59, 0xFF0000), LegacyMap.column(true, 128, 60, nether));
        assertEquals(MapView.pack(127, 0x700200), LegacyMap.column(true, 128, 130, nether), "on the roof");
        assertEquals(MapView.UNLOADED, LegacyMap.column(true, 128, 100, y -> y < 40 ? 1 : 0), "deeper than the slice");
        assertEquals(MapView.UNLOADED, LegacyMap.column(true, 128, 0, y -> y < 0 ? 1 : 0));
    }

    @Test
    void the_marker_fov_is_the_last_world_fov_or_the_default() {
        assertEquals(70f, LegacyMap.fov(Float.NaN));
        assertEquals(70f, LegacyMap.fov(-1f));
        assertEquals(30f, LegacyMap.fov(30f));
    }
}
