package io.github.clemensjl.hengst.mod.modern;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNull;

import io.github.clemensjl.hengst.mod.common.platform.MapView;
import java.io.File;
import java.nio.file.Path;
import java.nio.file.Paths;
import org.junit.jupiter.api.Test;

/** M8 on 1.21.11 and 26.3: the surface column, the instance's screenshot folder, the save folder, the marker FOV. */
class ModernMapTest {
    @Test
    void the_column_is_the_top_block_with_a_map_colour_never_deeper_than_a_few_blocks() {
        // top block at 70 has a colour
        assertEquals(MapView.pack(70, 0x7FB238), ModernMap.surface(71, -64, y -> y == 70 ? 0x7FB238 : 0x707070));
        // glass (no map colour) on top: the block below shows, as the game's maps do
        assertEquals(MapView.pack(68, 0x707070), ModernMap.surface(71, -64, y -> y >= 69 ? 0 : 0x707070));
        // nothing with a colour within the few blocks below the top: no colour, the column stays dark
        assertEquals(MapView.UNLOADED, ModernMap.surface(71, -64, y -> 0));
        // an empty column (the void, a fresh chunk)
        assertEquals(MapView.UNLOADED, ModernMap.surface(-64, -64, y -> 0x7FB238));
    }

    static final int ROOF = 0x700200;
    static final int FLOOR = 0xFF0000;
    static final int WALL = 0x707070;

    /** A Nether column: roof 120 to 127, a cave from 60 to 119, floor at 59 and below. */
    static int nether(int y) {
        return y >= 120 && y <= 127 ? ROOF : y <= 59 ? FLOOR : 0;
    }

    @Test
    void under_a_ceiling_the_map_shows_the_players_level_instead_of_the_roof() {
        assertEquals(MapView.pack(127, ROOF), ModernMap.column(false, 128, 0, 60, ModernMapTest::nether),
                "without a ceiling the top, wherever the player is: no cave view");
        assertEquals(ModernMap.surface(128, 0, ModernMapTest::nether),
                ModernMap.column(false, 128, 0, 60, ModernMapTest::nether));
        assertEquals(MapView.pack(59, FLOOR), ModernMap.column(true, 128, 0, 60, ModernMapTest::nether),
                "the floor the player stands on");
        assertEquals(MapView.pack(61, WALL),
                ModernMap.column(true, 128, 0, 60, y -> y == 61 ? WALL : nether(y)), "a wall at head height");
        assertEquals(MapView.pack(127, ROOF), ModernMap.column(true, 128, 0, 130, ModernMapTest::nether),
                "on top of the roof: the roof");
        assertEquals(MapView.UNLOADED, ModernMap.column(true, 128, 0, 100, y -> y < 40 ? FLOOR : 0),
                "a drop deeper than the slice stays dark");
        assertEquals(MapView.UNLOADED, ModernMap.column(true, 128, 0, 0, y -> y < 0 ? FLOOR : 0), "never below minY");
    }

    @Test
    void the_screenshot_folder_is_the_games_own_below_the_instance() {
        File game = new File("instance");
        assertEquals(game.toPath().resolve("screenshots"), ModernPlatform.screenshotsDir(game));
        assertNull(ModernPlatform.screenshotsDir(null));
    }

    @Test
    void the_save_folder_name_comes_from_the_world_path() {
        assertEquals("New World", ModernPlatform.saveFolder(Paths.get("saves", "New World", ".")));
        assertEquals("x", ModernPlatform.saveFolder(Paths.get("x")));
        assertNull(ModernPlatform.saveFolder(null));
        assertNull(ModernPlatform.saveFolder(Path.of("")));
    }

    @Test
    void the_marker_fov_is_the_last_world_fov_or_the_default() {
        assertEquals(70f, ModernMap.fov(Float.NaN));
        assertEquals(70f, ModernMap.fov(0f));
        assertEquals(70f, ModernMap.fov(500f));
        assertEquals(30f, ModernMap.fov(30f), "a zoom counts");
    }
}
