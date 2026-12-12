package io.github.clemensjl.hengst.mod.legacy;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.files.SafeFiles;
import io.github.clemensjl.hengst.mod.common.hud.HudModule;
import io.github.clemensjl.hengst.mod.common.map.MinimapModule;
import io.github.clemensjl.hengst.mod.common.map.Waypoint;
import io.github.clemensjl.hengst.mod.common.map.WaypointListScreen;
import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.DynamicImage;
import io.github.clemensjl.hengst.mod.common.platform.MapView;
import io.github.clemensjl.hengst.mod.common.platform.Platform;
import io.github.clemensjl.hengst.mod.common.shots.GalleryScreen;
import io.github.clemensjl.hengst.mod.common.shots.ScreenshotLibrary;
import io.github.clemensjl.hengst.mod.common.ui.Widget;
import java.awt.image.BufferedImage;
import java.io.ByteArrayOutputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.lang.reflect.Field;
import java.nio.charset.StandardCharsets;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.attribute.FileTime;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.Callable;
import java.util.concurrent.TimeUnit;
import java.util.zip.CRC32;
import java.util.zip.Deflater;
import java.util.zip.DeflaterOutputStream;
import net.minecraft.block.BlockState;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gui.hud.ChatHud;
import net.minecraft.client.gui.hud.ChatHudLine;
import net.minecraft.client.network.PlayerListEntry;
import net.minecraft.scoreboard.Scoreboard;
import net.minecraft.scoreboard.Team;
import net.minecraft.text.LiteralText;
import net.minecraft.util.math.BlockPos;
import org.apache.logging.log4j.LogManager;
import org.apache.logging.log4j.Logger;
import org.lwjgl.input.Keyboard;

/**
 * M8 in a 1.8.9 single-player world: screenshots (43), waypoints (44), minimap (45), and the nick hider's word
 * boundaries (47) in chat and in a team prefix. The server lock and the second world are steps of the manual test
 * (docs). Called from the game test thread. Every step after the first block prepares its own patch of the flat world
 * ({@link #reset}) and its own feature state, and leaves the patch flat again.
 */
final class LegacyMapGameSteps {
    private static final Logger LOGGER = LogManager.getLogger("hengst-gametest");
    private static final int MARKER_RGB = 0x55FFFF;
    private static final int MARKER_ARGB = 0xFF55FFFF;
    private static final int CELL_BG_RGB = 0x202020;
    private static final String HUGE_PNG = "hengst-43-oversized.png";
    private static final String NICK_TEAM = "hengst_nick";

    private LegacyMapGameSteps() {}

    static void run(final HengstCore core) throws Exception {
        final Platform platform = core.context().platform();
        int[] site = null;
        try {
            long s = onClient(() -> {
                MinecraftClient mc = MinecraftClient.getInstance();
                return platform.map().surface((int) Math.floor(mc.player.x), (int) Math.floor(mc.player.z));
            });
            check(s != MapView.UNLOADED, "the column under the player is loaded");
            long far = onClient(() -> platform.map().surface((int) MinecraftClient.getInstance().player.x + 100_000, 0));
            check(far == MapView.UNLOADED, "a column far away is not loaded and not loaded by the map");
            check("minecraft:overworld".equals(onClient(() -> platform.game().dimensionId())), "dimension id");
            check(onClient(() -> platform.game().singleplayerWorld()) != null, "save folder in single player");
            pass("45 surface of loaded columns, 44 dimension and save folder");

            boolean made = onClient(() -> {
                DynamicImage img = platform.createImage(4, 4);
                if (img == null) {
                    return false;
                }
                int[] px = new int[16];
                Arrays.fill(px, 0xFFFF0000);
                img.upload(px);
                img.close();
                img.close();
                return true;
            });
            check(made, "a texture is made, filled and released twice without error");
            pass("dynamic texture");

            onClient(() -> {
                core.activeProfile().module("waypoints").setEnabled(true);
                core.activeProfile().module("minimap").setEnabled(true);
                core.applyConfigForTest();
                return null;
            });
            sleepTicks(3);
            check(onClient(() -> FeatureState.on(44) && FeatureState.on(45)), "waypoints and minimap on");
            final int add = keyIndex(core, "waypoints.add");
            onClient(() -> {
                core.onFeatureKey(add, true);
                core.onFeatureKey(add, false);
                return null;
            });
            check(onClient(() -> core.waypoints().points().size()) == 1, "a key adds one waypoint");
            sleepTicks(60);
            String folder = onClient(() -> platform.game().singleplayerWorld());
            Path file = platform.configDir().resolve("hengst/waypoints")
                    .resolve(SafeFiles.hashedName("waypoints", "world\u0000" + folder));
            check(Files.isRegularFile(file), "the list is saved under hengst/waypoints with a hashed name");
            pass("44 add and save; 45 minimap on (visual check in the manual test)");

            onClient(() -> {
                core.activeProfile().module("screenshots").setEnabled(true);
                core.applyConfigForTest();
                return null;
            });
            final int open = keyIndex(core, "screenshots.open");
            onClient(() -> {
                core.onFeatureKey(open, true);
                core.onFeatureKey(open, false);
                return null;
            });
            sleepTicks(10);
            check(onClient(() -> MinecraftClient.getInstance().currentScreen instanceof LegacyScreenHost),
                    "the gallery opens");
            onClient(() -> {
                MinecraftClient.getInstance().setScreen(null);
                return null;
            });
            sleepTicks(2);
            check(onClient(() -> MinecraftClient.getInstance().currentScreen == null), "the gallery closes");
            pass("43 gallery opens and closes");

            site = site(platform);
            galleryPages(core, platform);
            markers(core, site);
            waypointFile(core, platform, site);
            minimapColours(core, site);
            minimapDimensions(core, site);
            costs(core, site);
            nickBoundaries(core);
        } finally {
            onClient(() -> {
                MinecraftClient mc = MinecraftClient.getInstance();
                mc.options.perspective = 0;
                for (String id : new String[] {"screenshots", "waypoints", "minimap", "freelook", "nick_hider"}) {
                    core.activeProfile().module(id).setEnabled(false);
                }
                core.applyConfigForTest();
                mc.setScreen(null);
                return null;
            });
            if (site != null) {
                reset(site);
            }
        }
    }

    // ---- 43: the gallery with real screenshots ----

    /**
     * Three real screenshots by the game's own function into the run folder's screenshots folder, then a PNG of
     * 4097 x 4097 pixels (more than the decoder's 4096 x 4096) written there as the newest file. The gallery shows the
     * oversized file as a placeholder cell only and the real ones as pictures, turns a page (the textures of the page
     * before are released), opens a detail view, Escape back, Escape closes; every texture it made is released.
     */
    private static void galleryPages(final HengstCore core, Platform platform) throws Exception {
        LegacyGameTest.setEnabled(core, "screenshots", true);
        Path dir = platform.screenshotsDir();
        check(dir != null, "a screenshots folder in the run folder");
        Path huge = dir.resolve(HUGE_PNG);
        try {
            LegacyGameTest.clearChat();
            for (String n : new String[] {"a", "b", "c"}) {
                LegacyGameTest.shot("hengst-43-real-" + n);
                check(Files.isRegularFile(dir.resolve("hengst-43-real-" + n + ".png")),
                        "the game's screenshot lands in the gallery's folder");
            }
            Files.write(huge, hugePng(4097, 4097));
            // Newest by modification time, so it is the first cell; the real ones follow.
            Files.setLastModifiedTime(huge, FileTime.fromMillis(System.currentTimeMillis() + 60_000L));
            check(Files.size(huge) < 1_000_000L, "the oversized PNG stays small on disk: " + Files.size(huge));

            openByKey(core, "screenshots.open");
            waitFor(() -> {
                GalleryScreen g = gallery();
                return field(g, "shots") != null && slotDone(g, 0) && slotDone(g, 1);
            }, 30_000, "the gallery lists the folder and decodes the first two cells");
            Object[] first = onClient(() -> {
                GalleryScreen g = gallery();
                List<?> shots = (List<?>) field(g, "shots");
                DynamicImage[] thumbs = (DynamicImage[]) field(g, "thumbs");
                boolean[] broken = (boolean[]) field(g, "broken");
                return new Object[] {((ScreenshotLibrary.Shot) shots.get(0)).name(), thumbs[0], broken[0], thumbs[1],
                    broken[1], shots.size(), field(g, "perPage"), g.cellOf(0), g.cellOf(1), guiSize()[0]};
            });
            check(HUGE_PNG.equals(first[0]), "the oversized PNG is the newest cell, got " + first[0]);
            check(first[1] == null && (Boolean) first[2], "the oversized PNG gets no texture, only the placeholder");
            check(first[3] != null && !(Boolean) first[4], "a real screenshot gets a texture");
            int total = (Integer) first[5];
            int perPage = (Integer) first[6];
            int[] cell0 = (int[]) first[7];
            int[] cell1 = (int[]) first[8];
            int guiW = (Integer) first[9];
            LegacyGameTest.settle();
            BufferedImage img = LegacyGameTest.shot("hengst-43-gallery-placeholder");
            double s = img.getWidth() / (double) guiW;
            double bg0 = share(img, cell0, s, CELL_BG_RGB, 6);
            double bg1 = share(img, cell1, s, CELL_BG_RGB, 6);
            check(bg0 > 0.7, "the oversized cell is the empty placeholder (cell background " + pct(bg0) + ")");
            check(bg1 < 0.5, "the real screenshot is drawn in its cell (cell background " + pct(bg1) + ")");
            pass("43 a PNG over 4096 x 4096 pixels shows only the placeholder, real screenshots show their picture"
                    + " (pixels: " + pct(bg0) + " / " + pct(bg1) + " cell background)");

            if (total > perPage) {
                waitFor(() -> pageDone(gallery()), 30_000, "every cell of the first page decoded");
                final List<DynamicImage> page0 = onClient(() -> images(gallery()));
                check(!page0.isEmpty(), "textures on the first page");
                LegacyGameTest.key(Keyboard.KEY_RIGHT, (char) 0);
                check(onClient(() -> (Integer) field(gallery(), "page")) == 1, "the right arrow turns the page");
                check(onClient(() -> closedAll(page0)), "the first page's " + page0.size()
                        + " textures are released when the page turns");
                pass("43 the next page; the textures of the page before are released (" + page0.size() + ")");
            } else {
                LOGGER.warn("[hengst-gametest] OPEN 43 page turn: only {} screenshots for {} cells per page", total,
                        perPage);
            }

            waitFor(() -> slotDone(gallery(), 0), 30_000, "the first cell of this page decoded");
            int[] cell = onClient(() -> gallery().cellOf(0));
            LegacyGameTest.click(0, cell[0] + cell[2] / 2, cell[1] + cell[3] / 2);
            LegacyGameTest.waitTicks(1);
            check(onClient(() -> (Integer) field(gallery(), "detail")) >= 0, "a click opens the detail view");
            waitFor(() -> field(gallery(), "detailImage") != null || (Boolean) field(gallery(), "detailBroken"),
                    30_000, "the detail picture decoded");
            final DynamicImage detail = onClient(() -> (DynamicImage) field(gallery(), "detailImage"));
            final List<DynamicImage> page = onClient(() -> images(gallery()));
            LegacyGameTest.settle();
            LegacyGameTest.shot("hengst-43-gallery-detail");
            LegacyGameTest.key(Keyboard.KEY_ESCAPE, (char) 0);
            check(onClient(() -> MinecraftClient.getInstance().currentScreen instanceof LegacyScreenHost),
                    "Escape in the detail view goes back to the grid");
            check(onClient(() -> (Integer) field(gallery(), "detail")) == -1, "the grid again");
            if (detail != null) {
                check(onClient(() -> ((LegacyImage) detail).glId() == -1), "the detail texture is released");
            }
            final GalleryScreen g = onClient(LegacyMapGameSteps::gallery);
            LegacyGameTest.key(Keyboard.KEY_ESCAPE, (char) 0);
            waitFor(() -> MinecraftClient.getInstance().currentScreen == null, 3_000, "Escape closes the gallery");
            check(onClient(() -> (Boolean) field(g, "released")), "the gallery released itself");
            check(onClient(() -> closedAll(page)), "every thumbnail texture is released on close (" + page.size() + ")");
            pass("43 detail view, Escape back, Escape closes; " + (detail == null ? "no detail texture" : "detail and ")
                    + page.size() + " thumbnail textures released");
        } finally {
            onClient(() -> {
                if (MinecraftClient.getInstance().currentScreen instanceof LegacyScreenHost) {
                    MinecraftClient.getInstance().setScreen(null);
                }
                return null;
            });
            Files.deleteIfExists(huge);
            LegacyGameTest.setEnabled(core, "screenshots", false);
        }
    }

    /** Client thread. */
    private static GalleryScreen gallery() throws Exception {
        Object s = MinecraftClient.getInstance().currentScreen;
        check(s instanceof LegacyScreenHost, "the gallery is open, got " + s);
        Object screen = field(((LegacyScreenHost) s).ui(), "screen");
        check(screen instanceof GalleryScreen, "the open screen is the gallery, got " + screen);
        return (GalleryScreen) screen;
    }

    /** Client thread: the cell has its texture or is marked as not decodable. */
    private static boolean slotDone(GalleryScreen g, int i) throws Exception {
        DynamicImage[] thumbs = (DynamicImage[]) field(g, "thumbs");
        boolean[] broken = (boolean[]) field(g, "broken");
        return i < thumbs.length && (thumbs[i] != null || broken[i]);
    }

    private static boolean pageDone(GalleryScreen g) throws Exception {
        List<?> shots = (List<?>) field(g, "shots");
        int first = (Integer) field(g, "page") * (Integer) field(g, "perPage");
        DynamicImage[] thumbs = (DynamicImage[]) field(g, "thumbs");
        for (int i = 0; i < thumbs.length && first + i < shots.size(); i++) {
            if (!slotDone(g, i)) {
                return false;
            }
        }
        return true;
    }

    private static List<DynamicImage> images(GalleryScreen g) throws Exception {
        List<DynamicImage> out = new ArrayList<DynamicImage>();
        for (DynamicImage d : (DynamicImage[]) field(g, "thumbs")) {
            if (d != null) {
                out.add(d);
            }
        }
        return out;
    }

    private static boolean closedAll(List<DynamicImage> images) {
        for (DynamicImage d : images) {
            if (((LegacyImage) d).glId() != -1) {
                return false;
            }
        }
        return true;
    }

    // ---- 44: markers in every view, rename, hide, remove ----

    /**
     * Two waypoints on the line the player looks along: A 16 blocks ahead (south), B 16 blocks behind. First person
     * draws A under the crosshair, not B; third person from behind A; from the front B, not A; freelook keeps A while the
     * player turns away. Then through the list screen with real clicks: rename A, hide it (its marker is gone), remove B.
     */
    private static void markers(final HengstCore core, int[] s) throws Exception {
        reset(s);
        LegacyGameTest.setEnabled(core, "minimap", false);
        LegacyGameTest.setEnabled(core, "waypoints", true);
        LegacyGameTest.setOption(core, "waypoints", "names", true);
        LegacyGameTest.setOption(core, "waypoints", "distance", true);
        twoPoints(core, s);
        boolean freelookHeld = false;
        try {
            perspective(0);
            final float fov1 = onClient(() -> LegacyMap.fov(LegacyCamera.lastWorldFov()));
            Recorder r1 = markerShot(core, "hengst-44-marker-first-person", "Waypoint 1", "Waypoint 2");
            int[] a1 = r1.marker("Waypoint 1");
            check(Math.abs(a1[0] - r1.w / 2) <= 2, "first person: A under the crosshair horizontally, x " + a1[0]);
            int off1 = a1[1] - r1.h / 2;
            double want1 = (r1.h / 2.0) / Math.tan(Math.toRadians(fov1) / 2) * 1.12 / 16.0;
            check(Math.abs(off1 - want1) <= 2.5, "first person: A " + off1 + " GUI px below the centre, projected "
                    + String.format(Locale.ROOT, "%.1f", want1));
            pass("44 marker in first person: A drawn at its projected spot (pixels), B behind the camera not drawn");

            perspective(1);
            Recorder rb = markerShot(core, "hengst-44-marker-third-back", "Waypoint 1", "Waypoint 2");
            int[] ab = rb.marker("Waypoint 1");
            check(Math.abs(ab[0] - rb.w / 2) <= 3, "third person back: A near the centre, x " + ab[0]);
            check(ab[1] >= rb.h / 2 && ab[1] <= a1[1] + 1, "third person back: A farther away, so nearer the centre: "
                    + ab[1] + " (first person " + a1[1] + ")");
            perspective(2);
            Recorder rf = markerShot(core, "hengst-44-marker-third-front", "Waypoint 2", "Waypoint 1");
            int[] bf = rf.marker("Waypoint 2");
            check(Math.abs(bf[0] - rf.w / 2) <= 3, "third person front: B near the centre, x " + bf[0]);
            perspective(0);
            pass("44 marker in third person (new on 1.8.9): from behind A, from the front B (pixels)");

            LegacyGameTest.setEnabled(core, "freelook", true);
            LegacyGameTest.holdKey("key.hengst.freelook.hold", Keyboard.KEY_U, true);
            freelookHeld = true;
            LegacyGameTest.waitTicks(3);
            check(onClient(() -> MinecraftClient.getInstance().options.perspective) == 1, "freelook: third person");
            LegacyGameTest.face(90f);
            Recorder rl = markerShot(core, "hengst-44-marker-freelook", "Waypoint 1", "Waypoint 2");
            int[] al = rl.marker("Waypoint 1");
            check(Math.abs(al[0] - rl.w / 2) <= 3, "freelook: A stays at the centre while the player looks west, x "
                    + al[0]);
            LegacyGameTest.holdKey("key.hengst.freelook.hold", Keyboard.KEY_U, false);
            freelookHeld = false;
            LegacyGameTest.waitTicks(3);
            LegacyGameTest.setEnabled(core, "freelook", false);
            LegacyGameTest.face(0f);
            pass("44 marker with freelook: follows the camera, not the player (pixels)");

            openByKey(core, "waypoints.list");
            clickButton(0, 1); // row 0: remove, rename, hide
            for (int i = 0; i < 16; i++) {
                LegacyGameTest.key(Keyboard.KEY_BACK, (char) 0);
            }
            LegacyGameTest.key(Keyboard.KEY_H, 'H');
            LegacyGameTest.key(Keyboard.KEY_O, 'o');
            LegacyGameTest.key(Keyboard.KEY_M, 'm');
            LegacyGameTest.key(Keyboard.KEY_E, 'e');
            LegacyGameTest.key(Keyboard.KEY_RETURN, (char) 13);
            check("Home".equals(onClient(() -> core.waypoints().points().get(0).name())), "renamed to Home");
            clickButton(0, 2);
            check(!onClient(() -> core.waypoints().points().get(0).visible()), "Hide hides A");
            LegacyGameTest.key(Keyboard.KEY_ESCAPE, (char) 0);
            waitFor(() -> MinecraftClient.getInstance().currentScreen == null, 3_000, "Escape closes the list");
            LegacyGameTest.clearChat();
            Recorder rh = record(core);
            check(rh.marker("Home") == null && rh.marker("Waypoint 1") == null, "no marker for the hidden point: "
                    + rh.labels);
            BufferedImage hidden = LegacyGameTest.shot("hengst-44-marker-hidden");
            int left = markerPixels(hidden, rh.w, a1);
            int area = markerArea(hidden, rh.w);
            check(left <= area / 8, "the hidden marker is gone from the screen: " + left + " of " + area + " pixels");
            pass("44 rename and hide through the list (the hidden marker is gone, pixels)");

            openByKey(core, "waypoints.list");
            clickButton(1, 0);
            check(onClient(() -> core.waypoints().points().size()) == 2, "the first click only asks");
            clickButton(1, 0);
            List<String> rest = onClient(() -> names(core));
            check(rest.equals(Arrays.asList("Home")), "the second click removes B: " + rest);
            LegacyGameTest.key(Keyboard.KEY_ESCAPE, (char) 0);
            waitFor(() -> MinecraftClient.getInstance().currentScreen == null, 3_000, "Escape closes the list");
            pass("44 remove through the list (a second click confirms)");
        } finally {
            if (freelookHeld) {
                LegacyGameTest.holdKey("key.hengst.freelook.hold", Keyboard.KEY_U, false);
            }
            onClient(() -> {
                MinecraftClient mc = MinecraftClient.getInstance();
                if (mc.currentScreen instanceof LegacyScreenHost) {
                    mc.setScreen(null);
                }
                mc.options.perspective = 0;
                core.activeProfile().module("freelook").setEnabled(false);
                core.applyConfigForTest();
                return null;
            });
            clearPoints(core);
            LegacyGameTest.setEnabled(core, "waypoints", false);
        }
    }

    private static void perspective(final int view) throws Exception {
        onClient(() -> {
            MinecraftClient.getInstance().options.perspective = view;
            return null;
        });
        LegacyGameTest.settle();
    }

    /** Waypoint 1 sixteen blocks south of the site's centre, Waypoint 2 sixteen blocks north; the player back between. */
    private static void twoPoints(final HengstCore core, int[] s) throws Exception {
        // The store loads after the gate opens; adding or clearing before that would race the load.
        waitFor(() -> field(core.waypoints(), "key") != null && !(Boolean) field(core.waypoints(), "loading"), 10_000,
                "the waypoint store of this world loaded");
        clearPoints(core);
        final int add = keyIndex(core, "waypoints.add");
        for (int dz : new int[] {16, -16}) {
            tp(s[0] + 0.5, s[1] + 1, s[2] + dz + 0.5, 0f);
            onClient(() -> {
                core.onFeatureKey(add, true);
                core.onFeatureKey(add, false);
                return null;
            });
        }
        tp(s[0] + 0.5, s[1] + 1, s[2] + 0.5, 0f);
        List<Waypoint> pts = onClient(() -> new ArrayList<Waypoint>(core.waypoints().points()));
        check(pts.size() == 2, "two waypoints added, got " + pts.size());
        check(pts.get(0).x() == s[0] && pts.get(0).y() == s[1] + 1 && pts.get(0).z() == s[2] + 16
                && pts.get(1).z() == s[2] - 16, "the points are where the player stood");
    }

    /** Records the HUD, checks the marker {@code want} is drawn and {@code notWanted} is not, and finds it in pixels. */
    private static Recorder markerShot(HengstCore core, String name, String want, String notWanted) throws Exception {
        LegacyGameTest.clearChat();
        Recorder r = record(core);
        int[] m = r.marker(want);
        check(m != null, name + ": marker " + want + " drawn, labels " + r.labels);
        check(r.marker(notWanted) == null, name + ": no marker for " + notWanted + ", labels " + r.labels);
        BufferedImage img = LegacyGameTest.shot(name);
        int n = markerPixels(img, r.w, m);
        int area = markerArea(img, r.w);
        check(n >= area / 2, name + ": marker pixels on the screen " + n + " of " + area);
        return r;
    }

    private static void clickButton(final int row, final int which) throws Exception {
        int[] b = onClient(() -> {
            Object s = MinecraftClient.getInstance().currentScreen;
            check(s instanceof LegacyScreenHost, "a mod screen is open, got " + s);
            Object screen = field(((LegacyScreenHost) s).ui(), "screen");
            check(screen instanceof WaypointListScreen, "the waypoint list is open, got " + screen);
            List<?> widgets = (List<?>) field(screen, "widgets");
            int i = row * 3 + which;
            check(i < widgets.size(), "button " + i + " of " + widgets.size());
            Widget w = (Widget) widgets.get(i);
            return new int[] {w.x + w.w / 2, w.y + w.h / 2};
        });
        LegacyGameTest.click(0, b[0], b[1]);
        LegacyGameTest.settle();
    }

    // ---- 44: the file ----

    /**
     * The list file under config/hengst/waypoints of the run folder: a hashed name, no world folder or server name in
     * it; the list loads again after the store is reloaded (gate off and on); a damaged file is moved to .broken-* with
     * its bytes, and no file is overwritten.
     */
    private static void waypointFile(final HengstCore core, final Platform platform, int[] s) throws Exception {
        reset(s);
        LegacyGameTest.setEnabled(core, "waypoints", true);
        twoPoints(core, s);
        onClient(() -> {
            core.waypoints().rename(0, "Home");
            return null;
        });
        String folder = onClient(() -> platform.game().singleplayerWorld());
        Path dir = platform.configDir().resolve("hengst/waypoints");
        final Path file = dir.resolve(SafeFiles.hashedName("waypoints", "world\u0000" + folder));
        Path moved = null;
        try {
            waitFor(() -> readText(file).contains("Home"), 10_000, "the renamed list saved");
            check(file.getFileName().toString().matches("[0-9a-f]{32}\\.json"), "file name: 32 hex characters and"
                    + " .json, got " + file.getFileName());
            String json = readText(file);
            String scrubbed = json.replace("minecraft:overworld", "").replace("minecraft:the_nether", "")
                    .replace("minecraft:the_end", "");
            check(folder != null && !folder.isEmpty() && !scrubbed.contains(folder), "the world folder name "
                    + folder + " is not in the file: " + json);
            String lower = scrubbed.toLowerCase(Locale.ROOT);
            for (String server : new String[] {"server", "host", "address", "localhost", "127.0.0.1"}) {
                check(!lower.contains(server), "no server name or field in the file (" + server + "): " + json);
            }
            pass("44 file " + file.getFileName() + " under config/hengst/waypoints: hashed name, no world folder or"
                    + " server name inside");

            final List<String> before = onClient(() -> describe(core));
            LegacyGameTest.setEnabled(core, "waypoints", false);
            check(onClient(() -> core.waypoints().points().isEmpty()), "the list is empty while off");
            LegacyGameTest.setEnabled(core, "waypoints", true);
            waitFor(() -> core.waypoints().points().size() == before.size(), 10_000, "the list loads again");
            List<String> after = onClient(() -> describe(core));
            check(after.equals(before), "the reloaded list equals the saved one: " + before + " / " + after);
            pass("44 the list loads again after a reload of the store: " + after);

            LegacyGameTest.setEnabled(core, "waypoints", false);
            LegacyGameTest.waitTicks(20); // the save of the gate change has run on the file thread
            final Map<Path, byte[]> older = brokenCopies(file);
            byte[] garbage = "{\"points\": [ this is not json \u0001".getBytes(StandardCharsets.UTF_8);
            Files.write(file, garbage);
            LegacyGameTest.setEnabled(core, "waypoints", true);
            waitFor(() -> brokenCopies(file).size() > older.size(), 10_000, "the damaged file moved aside");
            Map<Path, byte[]> now = brokenCopies(file);
            for (Path p : now.keySet()) {
                if (!older.containsKey(p)) {
                    moved = p;
                }
            }
            check(moved != null && now.size() == older.size() + 1, "exactly one new .broken-* file: " + now.keySet());
            check(moved.getFileName().toString().startsWith(file.getFileName() + ".broken-"), "name " + moved);
            check(Arrays.equals(now.get(moved), garbage), "the broken copy keeps the damaged bytes");
            check(!Files.exists(file), "the damaged file is moved, not copied or rewritten");
            check(onClient(() -> core.waypoints().points().isEmpty() && !core.waypoints().readOnly()),
                    "the list starts empty and can be saved");
            for (Map.Entry<Path, byte[]> e : older.entrySet()) {
                check(Arrays.equals(e.getValue(), now.get(e.getKey())), "an older broken copy is unchanged: " + e.getKey());
            }
            final int add = keyIndex(core, "waypoints.add");
            onClient(() -> {
                core.onFeatureKey(add, true);
                core.onFeatureKey(add, false);
                return null;
            });
            waitFor(() -> readText(file).contains("Waypoint 1"), 10_000, "a new list saved after the damage");
            check(Arrays.equals(Files.readAllBytes(moved), garbage), "the broken copy is still unchanged after the"
                    + " next save");
            pass("44 a damaged file is renamed to " + moved.getFileName() + " with its bytes; no file overwritten");
        } finally {
            clearPoints(core);
            LegacyGameTest.setEnabled(core, "waypoints", false);
            if (moved != null) {
                Files.deleteIfExists(moved);
            }
        }
    }

    private static Map<Path, byte[]> brokenCopies(Path file) throws IOException {
        Map<Path, byte[]> out = new HashMap<Path, byte[]>();
        String prefix = file.getFileName() + ".broken-";
        try (DirectoryStream<Path> ds = Files.newDirectoryStream(file.getParent())) {
            for (Path p : ds) {
                if (p.getFileName().toString().startsWith(prefix)) {
                    out.put(p, Files.readAllBytes(p));
                }
            }
        }
        return out;
    }

    private static List<String> describe(HengstCore core) {
        List<String> out = new ArrayList<String>();
        for (Waypoint w : core.waypoints().points()) {
            out.add(w.name() + "@" + w.x() + "," + w.y() + "," + w.z() + "," + w.dimension() + "," + w.visible());
        }
        return out;
    }

    // ---- 45: colours, shading, moving, dimensions ----

    /**
     * Blocks of known material colour east (gold, with a raised strip) and west (red wool) of the player, minimap size
     * 128 (one GUI pixel per block): each sampled block's pixel is its colour shaded (flat 220, higher than the block to
     * the north 255, lower 180), in the module's picture and on the screen. Moving 8 blocks east shifts the picture 8
     * pixels west. Under a closed roof (a cave with a gold floor) the map shows the roof.
     */
    private static void minimapColours(final HengstCore core, int[] s) throws Exception {
        final int x = s[0];
        final int g = s[1];
        final int z = s[2];
        reset(s);
        LegacyGameTest.setEnabled(core, "waypoints", false);
        LegacyGameTest.command(fill(x + 4, g, z - 5, x + 14, g, z + 5, "minecraft:gold_block"));
        LegacyGameTest.command(fill(x + 4, g + 1, z + 1, x + 14, g + 1, z + 2, "minecraft:gold_block"));
        LegacyGameTest.command(fill(x - 14, g, z - 5, x - 4, g, z + 5, "minecraft:wool 14"));
        LegacyGameTest.setOption(core, "minimap", "size", 128);
        LegacyGameTest.setEnabled(core, "minimap", true);
        try {
            LegacyGameTest.waitTicks(2 * MinimapModule.TICKS_PER_SCAN + 5);
            int[][] cases = {
                {x + 9, z - 3, g, 220},      // gold, flat
                {x + 9, z + 1, g + 1, 255},  // the strip's first row: higher than the block to the north
                {x + 9, z + 2, g + 1, 220},  // the strip's second row: as high as the one to the north
                {x + 9, z + 3, g, 180},      // south of the strip: lower than the block to the north
                {x - 9, z - 3, g, 220},      // red wool, flat
                {x + 2, z - 8, g, 220},      // grass, flat
            };
            String seen = sample(core, cases, "hengst-45-minimap-colours", x, z);
            pass("45 minimap colours and shading: material colour x 220 flat, 255 a step up, 180 a step down (" + seen
                    + ")");

            tp(x + 8.5, g + 1, z + 0.5, 0f);
            LegacyGameTest.waitTicks(2 * MinimapModule.TICKS_PER_SCAN + 5);
            final MinimapModule map = (MinimapModule) core.registry().byId("minimap");
            int cx = onClient(() -> (Integer) field(map, "centreX"));
            check(cx == x + 8, "the map's centre follows the player: " + cx);
            sample(core, cases, "hengst-45-minimap-moved", x + 8, z);
            pass("45 moving 8 blocks east shifts the picture 8 pixels west");

            reset(s);
            LegacyGameTest.command(fill(x - 4, g + 1, z - 4, x + 4, g + 5, z + 4, "minecraft:stone") + " 0 hollow");
            LegacyGameTest.command(fill(x - 3, g + 1, z - 3, x + 3, g + 1, z + 3, "minecraft:gold_block"));
            LegacyGameTest.command(fill(x - 4, g + 5, z - 4, x + 4, g + 5, z + 4, "minecraft:grass"));
            tp(x + 0.5, g + 2, z + 0.5, 0f);
            LegacyGameTest.waitTicks(2 * MinimapModule.TICKS_PER_SCAN + 5);
            long top = onClient(() -> core.context().platform().map().surface(x + 2, z + 2));
            check(top != MapView.UNLOADED && MapView.y(top) == g + 5, "the column in the cave maps the roof at "
                    + (g + 5) + ", got " + (top == MapView.UNLOADED ? "unloaded" : MapView.y(top)));
            int gold = onClient(() -> shade(colour(x + 2, g + 1, z + 2), 220));
            int[][] cave = {{x + 2, z + 2, g + 5, 220}, {x - 2, z + 2, g + 5, 220}};
            sample(core, cave, "hengst-45-minimap-cave", x, z);
            int[] px = (int[]) onClient(() -> field(map, "pixels"));
            check(px[index(2, 2)] != gold, "the cave floor (gold) is not on the map");
            pass("45 overworld: in a closed cave the map shows the surface, never the cave floor");
        } finally {
            LegacyGameTest.setEnabled(core, "minimap", false);
            reset(s);
        }
    }

    /**
     * Each case's block in the module's picture (exact) and on the screen (within 12 per channel): its material
     * colour, shaded. {@code cx, cz}: the player's block, the picture's centre. Returns what was seen, for the log.
     */
    private static String sample(HengstCore core, final int[][] cases, String name, final int cx, final int cz)
            throws Exception {
        final MinimapModule map = (MinimapModule) core.registry().byId("minimap");
        LegacyGameTest.clearChat();
        onClient(() -> {
            MinecraftClient.getInstance().notification.reset();
            return null;
        });
        LegacyGameTest.settle();
        Recorder r = record(core);
        check(r.image != null && r.image[2] == MinimapModule.SIZE && r.image[3] == MinimapModule.SIZE,
                "the minimap is drawn 128 x 128 GUI pixels: " + Arrays.toString(r.image));
        final int[] expected = new int[cases.length];
        int[] state = onClient(() -> {
            check((Integer) field(map, "centreX") == cx && (Integer) field(map, "centreZ") == cz, "map centre");
            int[] px = (int[]) field(map, "pixels");
            int[] out = new int[cases.length];
            for (int k = 0; k < cases.length; k++) {
                int[] c = cases[k];
                expected[k] = shade(colour(c[0], c[2], c[1]), c[3]);
                out[k] = px[index(c[0] - cx, c[1] - cz)];
            }
            return out;
        });
        BufferedImage img = LegacyGameTest.shot(name);
        double sc = img.getWidth() / (double) r.w;
        StringBuilder seen = new StringBuilder();
        for (int k = 0; k < cases.length; k++) {
            int[] c = cases[k];
            check(state[k] == expected[k], name + ": block " + c[0] + "," + c[1] + " in the picture "
                    + hex(state[k]) + ", expected " + hex(expected[k]));
            int gx = r.image[0] + c[0] - cx + MinimapModule.SIZE / 2;
            int gy = r.image[1] + c[1] - cz + MinimapModule.SIZE / 2;
            int screen = img.getRGB((int) ((gx + 0.5) * sc), (int) ((gy + 0.5) * sc));
            check(near(screen, expected[k], 12), name + ": block " + c[0] + "," + c[1] + " on the screen "
                    + hex(screen) + ", expected " + hex(expected[k]));
            seen.append(k == 0 ? "" : ", ").append(hex(expected[k]));
        }
        return seen.toString();
    }

    /**
     * Overworld to the Nether through the server's own dimension change (1.8.9 has no /execute in; the game builds a
     * portal at the far arrival spot), an obsidian room with a gold floor below the Nether's roof far from that portal;
     * the map shows the room's floor at the player's level, not the roof. Back to the overworld (its return portal lands
     * thousands of blocks away), then /tp home: the map shows the surface again.
     */
    private static void minimapDimensions(final HengstCore core, int[] s) throws Exception {
        final int x = s[0];
        final int g = s[1];
        final int z = s[2];
        final Platform platform = core.context().platform();
        reset(s);
        LegacyGameTest.setOption(core, "minimap", "size", 128);
        LegacyGameTest.setEnabled(core, "minimap", true);
        LegacyGameTest.command("/effect @p 11 120 4 true");
        LegacyGameTest.command("/effect @p 12 120 0 true");
        // Nether coordinates far from x / 8, so neither portal the game builds is near the site.
        final int nx = x / 8 + 3000;
        final int nz = z / 8;
        final int fy = 64;
        try {
            changeDimension(-1);
            waitFor(() -> "minecraft:the_nether".equals(platform.game().dimensionId()), 20_000, "in the Nether");
            LegacyGameTest.waitTicks(20);
            LegacyGameTest.command("/tp @p " + (nx + 0.5) + " " + (fy + 1) + " " + (nz + 0.5) + " 0 0");
            LegacyGameTest.waitTicks(60); // the server generates and loads the chunks around the player
            LegacyGameTest.command(fill(nx - 6, fy, nz - 6, nx + 6, fy + 6, nz + 6, "minecraft:obsidian") + " 0 hollow");
            LegacyGameTest.command(fill(nx - 5, fy, nz - 5, nx + 5, fy, nz + 5, "minecraft:gold_block"));
            LegacyGameTest.command("/tp @p " + (nx + 0.5) + " " + (fy + 1) + " " + (nz + 0.5) + " 0 0");
            LegacyGameTest.waitTicks(2 * MinimapModule.TICKS_PER_SCAN + 10);
            long col = onClient(() -> platform.map().surface(nx + 3, nz + 3));
            check(col != MapView.UNLOADED && MapView.y(col) == fy, "the Nether column maps the floor at the player's"
                    + " level " + fy + ", got " + (col == MapView.UNLOADED ? "unloaded" : MapView.y(col)));
            int[][] floor = {{nx + 3, nz + 3, fy, 220}, {nx - 3, nz - 3, fy, 220}};
            String seen = sample(core, floor, "hengst-45-minimap-nether", nx, nz);
            pass("45 dimension change to the Nether: the map shows the room's floor at the player's level, not the"
                    + " roof (" + seen + ")");
            LegacyGameTest.command(fill(nx - 6, fy, nz - 6, nx + 6, fy + 6, nz + 6, "minecraft:air"));
        } finally {
            if ("minecraft:the_nether".equals(onClient(() -> platform.game().dimensionId()))) {
                changeDimension(0);
                waitFor(() -> "minecraft:overworld".equals(platform.game().dimensionId()), 20_000,
                        "back in the overworld");
                LegacyGameTest.waitTicks(20);
            }
            tp(x + 0.5, g + 1, z + 0.5, 0f);
            LegacyGameTest.command("/effect @p clear");
            LegacyGameTest.waitTicks(2 * MinimapModule.TICKS_PER_SCAN + 10);
        }
        try {
            int[][] grass = {{x + 3, z - 6, g, 220}};
            sample(core, grass, "hengst-45-minimap-overworld-again", x, z);
            pass("45 back in the overworld: the surface again");
        } finally {
            LegacyGameTest.setEnabled(core, "minimap", false);
        }
    }

    /** The integrated server moves its player to the dimension (-1 Nether, 0 overworld), as a portal does. */
    private static void changeDimension(final int dimension) throws Exception {
        onClient(() -> {
            final net.minecraft.server.integrated.IntegratedServer server = MinecraftClient.getInstance().getServer();
            server.submit(() -> {
                net.minecraft.entity.player.ServerPlayerEntity p = server.getPlayerManager().getPlayers().get(0);
                server.getPlayerManager().teleportToDimension(p, dimension);
            });
            return null;
        });
    }

    private static int index(int dx, int dz) {
        return (dz + MinimapModule.SIZE / 2) * MinimapModule.SIZE + dx + MinimapModule.SIZE / 2;
    }

    /** Client thread: the block's material colour, as the minimap reads it. */
    private static int colour(int x, int y, int z) {
        BlockState state = MinecraftClient.getInstance().world.getBlockState(new BlockPos(x, y, z));
        return state.getBlock().getMaterialColor(state).color;
    }

    /** As MinimapModule.shade: each channel times factor / 255, opaque. */
    private static int shade(int rgb, int factor) {
        int r = ((rgb >> 16) & 0xFF) * factor / 255;
        int g = ((rgb >> 8) & 0xFF) * factor / 255;
        int b = (rgb & 0xFF) * factor / 255;
        return 0xFF000000 | r << 16 | g << 8 | b;
    }

    // ---- costs ----

    /**
     * Reported like the other cost steps: the frame rate with the minimap and one marker on against both off, the
     * minimap's own time per frame and the hook time with the marker (the cost case's per-module timer), and the
     * allocation window (the core's frame call allocates nothing).
     */
    private static void costs(final HengstCore core, int[] s) throws Exception {
        reset(s);
        final String[] all = onClient(() -> {
            List<String> ids = new ArrayList<String>(Arrays.asList(LegacyGameTest.ALL_IDS));
            for (HudModule m : core.renderer().activeModules()) {
                if (!ids.contains(m.id()) && !"minimap".equals(m.id())) {
                    ids.add(m.id());
                }
            }
            return ids.toArray(new String[0]);
        });
        final boolean[] was = onClient(() -> {
            boolean[] out = new boolean[all.length];
            for (int i = 0; i < all.length; i++) {
                out[i] = core.activeProfile().module(all[i]).enabled();
            }
            return out;
        });
        onClient(() -> {
            core.renderer().setRenderTimes(LegacyGameTest.COST_TIMES);
            return null;
        });
        try {
            LegacyGameTest.enableOnly(core, all, new String[0]);
            LegacyGameTest.setEnabled(core, "minimap", false);
            LegacyGameTest.setEnabled(core, "waypoints", false);
            LegacyGameTest.waitTicks(5);
            long[] off = LegacyGameTest.frameRate();
            LegacyGameTest.setEnabled(core, "waypoints", true);
            twoPoints(core, s);
            LegacyGameTest.setOption(core, "minimap", "size", 128);
            LegacyGameTest.setEnabled(core, "minimap", true);
            LegacyGameTest.waitTicks(2 * MinimapModule.TICKS_PER_SCAN + 5);
            Recorder r = record(core);
            check(r.marker("Waypoint 1") != null && r.image != null, "minimap and marker drawn for the cost case");
            long[] on = LegacyGameTest.frameRate();
            long[] res = new long[1];
            String[] minimap = {"minimap"};
            long[] c = LegacyGameTest.costCase(core, all, "minimap+markers", minimap, minimap, "minimap", res);
            LOGGER.info("[hengst-gametest] COST minimap median {} ns (its own time per frame, 128 x 128 picture, the"
                    + " waypoint markers drawn after it in the hook time of the line above)", c[1]);
            LOGGER.info("[hengst-gametest] COST minimap+markers frame rate (reported, not judged; whole frames, the"
                    + " game's work included): fps off {}, on {}; bytes per second on the client thread off {}, on {}",
                    off[0], on[0], off[1], on[1]);
            LegacyGameTest.allocationWindow(core, minimap, "minimap and waypoint markers on");
            pass("45/44 cost measured: minimap " + c[1] + " ns per frame, " + off[0] + " -> " + on[0]
                    + " fps (reported, not judged); the core's frame call allocates nothing");
        } finally {
            onClient(() -> {
                core.renderer().setRenderTimes(null);
                for (int i = 0; i < all.length; i++) {
                    core.activeProfile().module(all[i]).setEnabled(was[i]);
                }
                core.activeProfile().module("minimap").setEnabled(false);
                core.applyConfigForTest();
                return null;
            });
            clearPoints(core);
            LegacyGameTest.setEnabled(core, "waypoints", false);
        }
    }

    // ---- 47: the nick hider's word boundaries ----

    /**
     * The own account name is replaced only as a whole name: "own1", "Xown" and "own" followed by a formatting code and
     * a digit are other account names and stay; formatting codes are no boundary. In a chat line and in a scoreboard
     * team's prefix and suffix around the own entry of the tab list.
     */
    private static void nickBoundaries(final HengstCore core) throws Exception {
        onClient(() -> {
            core.activeProfile().module("nick_hider").setOption("nick", "Ghost");
            core.activeProfile().module("nick_hider").setEnabled(true);
            core.applyConfigForTest();
            chatHud().clear();
            return null;
        });
        final String own = onClient(LegacyChat::ownName);
        check(own != null && own.matches("[A-Za-z0-9_]{3,16}"), "a valid own account name: " + own);
        try {
            final String line = "§a" + own + "1 hi X§c" + own + " §e" + own + " " + own + "§c1 end";
            onClient(() -> {
                chatHud().addMessage(new LiteralText(line));
                return null;
            });
            String shown = strip(onClient(LegacyMapGameSteps::newest));
            String want = own + "1 hi X" + own + " Ghost " + own + "1 end";
            check(shown.equals(want), "chat: only the whole own name is replaced, got \"" + shown + "\", want \"" + want
                    + "\"");
            pass("47 nick hider word boundaries in chat: " + own + "1, X" + own + " and " + own
                    + " before a code and a digit stay, " + own + " alone becomes the nick");

            String tab = onClient(() -> {
                MinecraftClient mc = MinecraftClient.getInstance();
                Scoreboard board = mc.world.getScoreboard();
                Team old = board.getTeam(NICK_TEAM);
                if (old != null) {
                    board.removeTeam(old);
                }
                Team team = board.addTeam(NICK_TEAM);
                team.setPrefix("§a" + own + "1 X" + own + "§r ");
                team.setSuffix("§b " + own + "§c1");
                board.addPlayerToTeam(own, NICK_TEAM);
                PlayerListEntry entry = mc.getNetworkHandler().getPlayerListEntry(mc.player.getUuid());
                return entry == null ? null : mc.inGameHud.getPlayerListWidget().getPlayerName(entry);
            });
            check(tab != null, "the own entry of the tab list");
            String tabShown = strip(tab);
            String tabWant = own + "1 X" + own + " Ghost " + own + "1";
            check(tabShown.equals(tabWant), "tab list with team prefix and suffix: got \"" + tabShown + "\", want \""
                    + tabWant + "\"");
            pass("47 nick hider word boundaries in a scoreboard team prefix and suffix (tab list): only the own name"
                    + " itself becomes the nick");
        } finally {
            onClient(() -> {
                MinecraftClient mc = MinecraftClient.getInstance();
                Scoreboard board = mc.world.getScoreboard();
                Team team = board.getTeam(NICK_TEAM);
                if (team != null) {
                    board.removeTeam(team);
                }
                core.activeProfile().module("nick_hider").setEnabled(false);
                core.applyConfigForTest();
                chatHud().clear();
                return null;
            });
        }
    }

    private static ChatHud chatHud() {
        return MinecraftClient.getInstance().inGameHud.getChatHud();
    }

    /** Client thread: the newest stored chat line as text (formatting codes of the text itself included). */
    @SuppressWarnings("unchecked")
    private static String newest() throws Exception {
        Field f = ChatHud.class.getDeclaredField("messages");
        f.setAccessible(true);
        List<ChatHudLine> stored = (List<ChatHudLine>) f.get(chatHud());
        return stored.isEmpty() ? "" : stored.get(0).getText().asUnformattedString();
    }

    /** The text without formatting codes (section sign and the code after it). */
    private static String strip(String s) {
        StringBuilder b = new StringBuilder(s.length());
        for (int i = 0; i < s.length(); i++) {
            if (s.charAt(i) == '§') {
                i++;
                continue;
            }
            b.append(s.charAt(i));
        }
        return b.toString();
    }

    // ---- the world and the input ----

    /** The player's block and the ground under it: {x, ground y, z}; the steps build around it. */
    private static int[] site(final Platform platform) throws Exception {
        return onClient(() -> {
            MinecraftClient mc = MinecraftClient.getInstance();
            int x = (int) Math.floor(mc.player.x);
            int z = (int) Math.floor(mc.player.z);
            long s = platform.map().surface(x, z);
            check(s != MapView.UNLOADED, "the site under the player is loaded");
            return new int[] {x, MapView.y(s), z};
        });
    }

    /** The site flat and empty again (grass at ground level, air above), the player on its centre looking south. */
    private static void reset(int[] s) throws Exception {
        int x = s[0];
        int g = s[1];
        int z = s[2];
        LegacyGameTest.command(fill(x - 20, g + 1, z - 24, x + 20, g + 8, z + 24, "minecraft:air"));
        LegacyGameTest.command(fill(x - 20, g, z - 24, x + 20, g, z + 24, "minecraft:grass"));
        LegacyGameTest.command("/kill @e[type=!Player,r=48]");
        tp(x + 0.5, g + 1, z + 0.5, 0f);
    }

    private static String fill(int x1, int y1, int z1, int x2, int y2, int z2, String block) {
        return "/fill " + x1 + " " + y1 + " " + z1 + " " + x2 + " " + y2 + " " + z2 + " " + block;
    }

    private static void tp(double x, int y, double z, float yaw) throws Exception {
        LegacyGameTest.command(String.format(Locale.ROOT, "/tp @p %.2f %d %.2f %.1f 0", x, y, z, yaw));
        LegacyGameTest.waitTicks(3);
        LegacyGameTest.face(yaw);
        LegacyGameTest.pitch(0f);
    }

    private static void openByKey(final HengstCore core, String key) throws Exception {
        final int i = keyIndex(core, key);
        onClient(() -> {
            core.onFeatureKey(i, true);
            core.onFeatureKey(i, false);
            return null;
        });
        waitFor(() -> MinecraftClient.getInstance().currentScreen instanceof LegacyScreenHost, 3_000, key + " opens");
        LegacyGameTest.settle();
    }

    private static void clearPoints(final HengstCore core) throws Exception {
        onClient(() -> {
            while (!core.waypoints().points().isEmpty()) {
                core.waypoints().remove(0);
            }
            return null;
        });
    }

    private static List<String> names(HengstCore core) {
        List<String> out = new ArrayList<String>();
        for (Waypoint w : core.waypoints().points()) {
            out.add(w.name());
        }
        return out;
    }

    private static Recorder record(final HengstCore core) throws Exception {
        return onClient(() -> {
            Recorder r = new Recorder(MinecraftClient.getInstance());
            core.onHudRender(r, 0.0F);
            return r;
        });
    }

    /** {GUI width, GUI height}; client thread. */
    private static int[] guiSize() {
        MinecraftClient mc = MinecraftClient.getInstance();
        int s = LegacyInput.guiScale(mc.width, mc.height, mc.options.guiScale, mc.forcesUnicodeFont());
        return new int[] {LegacyInput.guiSize(mc.width, s), LegacyInput.guiSize(mc.height, s)};
    }

    /** Polls the condition on the client thread until it holds, at most {@code maxMillis}. */
    private static void waitFor(Callable<Boolean> condition, long maxMillis, String what) throws Exception {
        long deadline = System.nanoTime() + maxMillis * 1_000_000L;
        while (!onClient(condition)) {
            if (System.nanoTime() > deadline) {
                throw new AssertionError("[hengst-gametest] FAIL " + what + " within " + maxMillis + " ms");
            }
            Thread.sleep(20);
        }
    }

    // ---- pixels ----

    /** Pixels within 40 of the marker colour in the marker's box (4 x 4 GUI pixels around its centre). */
    private static int markerPixels(BufferedImage img, int guiW, int[] m) {
        double s = img.getWidth() / (double) guiW;
        int n = 0;
        for (int y = (int) Math.floor((m[1] - 2) * s); y < Math.ceil((m[1] + 2) * s); y++) {
            for (int x = (int) Math.floor((m[0] - 2) * s); x < Math.ceil((m[0] + 2) * s); x++) {
                if (x >= 0 && y >= 0 && x < img.getWidth() && y < img.getHeight() && near(img.getRGB(x, y), MARKER_RGB, 40)) {
                    n++;
                }
            }
        }
        return n;
    }

    private static int markerArea(BufferedImage img, int guiW) {
        double s = img.getWidth() / (double) guiW;
        int side = (int) Math.round(4 * s);
        return side * side;
    }

    /** Share of the pixels inside a GUI rectangle {x, y, w, h} (2 GUI pixels in from its edge) near the colour. */
    private static double share(BufferedImage img, int[] r, double s, int rgb, int tol) {
        int n = 0;
        int all = 0;
        for (int y = (int) Math.ceil((r[1] + 2) * s); y < Math.floor((r[1] + r[3] - 2) * s); y++) {
            for (int x = (int) Math.ceil((r[0] + 2) * s); x < Math.floor((r[0] + r[2] - 2) * s); x++) {
                if (x < img.getWidth() && y < img.getHeight()) {
                    all++;
                    if (near(img.getRGB(x, y), rgb, tol)) {
                        n++;
                    }
                }
            }
        }
        return all == 0 ? 0 : n / (double) all;
    }

    private static boolean near(int c, int rgb, int tol) {
        return Math.abs(((c >> 16) & 255) - ((rgb >> 16) & 255)) <= tol
                && Math.abs(((c >> 8) & 255) - ((rgb >> 8) & 255)) <= tol
                && Math.abs((c & 255) - (rgb & 255)) <= tol;
    }

    private static String hex(int argb) {
        return String.format(Locale.ROOT, "#%06X", argb & 0xFFFFFF);
    }

    private static String pct(double share) {
        return Math.round(share * 100) + " %";
    }

    // ---- files (the run folder only) ----

    /**
     * A valid greyscale PNG of {@code w x h} pixels, all black: IHDR, one zlib-compressed IDAT (filter byte 0 per row),
     * IEND, each chunk with its CRC. A few kilobytes on disk for 4097 x 4097.
     */
    static byte[] hugePng(int w, int h) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        out.write(new byte[] {(byte) 0x89, 'P', 'N', 'G', '\r', '\n', 0x1A, '\n'});
        ByteArrayOutputStream ihdr = new ByteArrayOutputStream();
        DataOutputStream d = new DataOutputStream(ihdr);
        d.writeInt(w);
        d.writeInt(h);
        d.writeByte(8); // bit depth
        d.writeByte(0); // greyscale
        d.writeByte(0); // deflate
        d.writeByte(0); // adaptive filtering
        d.writeByte(0); // no interlace
        chunk(out, "IHDR", ihdr.toByteArray());
        ByteArrayOutputStream z = new ByteArrayOutputStream();
        Deflater deflater = new Deflater(Deflater.BEST_COMPRESSION);
        try (DeflaterOutputStream dz = new DeflaterOutputStream(z, deflater)) {
            byte[] row = new byte[1 + w];
            for (int y = 0; y < h; y++) {
                dz.write(row);
            }
        } finally {
            deflater.end();
        }
        chunk(out, "IDAT", z.toByteArray());
        chunk(out, "IEND", new byte[0]);
        return out.toByteArray();
    }

    private static void chunk(ByteArrayOutputStream out, String type, byte[] data) throws IOException {
        byte[] t = type.getBytes(StandardCharsets.US_ASCII);
        DataOutputStream d = new DataOutputStream(out);
        d.writeInt(data.length);
        d.write(t);
        d.write(data);
        CRC32 crc = new CRC32();
        crc.update(t);
        crc.update(data);
        d.writeInt((int) crc.getValue());
    }

    /** The file's text, or "" while it does not exist (or is being replaced). */
    private static String readText(Path p) {
        try {
            return Files.isRegularFile(p) ? new String(Files.readAllBytes(p), StandardCharsets.UTF_8) : "";
        } catch (IOException e) {
            return "";
        }
    }

    private static Object field(Object owner, String name) throws Exception {
        return LegacyGameTest.field(owner, name);
    }

    private static int keyIndex(HengstCore core, String id) {
        for (int i = 0; i < core.keySpecs().size(); i++) {
            if (core.keySpecs().get(i).id().equals(id)) {
                return i;
            }
        }
        throw new AssertionError("no key " + id);
    }

    private static void sleepTicks(int n) throws InterruptedException {
        Thread.sleep(n * 50L + 100L);
    }

    private static <T> T onClient(Callable<T> task) throws Exception {
        try {
            return MinecraftClient.getInstance().execute(task).get(10, TimeUnit.SECONDS);
        } catch (java.util.concurrent.ExecutionException e) {
            Throwable cause = e.getCause();
            if (cause instanceof Exception) {
                throw (Exception) cause;
            }
            if (cause instanceof Error) {
                throw (Error) cause;
            }
            throw e;
        }
    }

    private static void pass(String step) {
        LOGGER.info("[hengst-gametest] PASS {}", step);
    }

    private static void check(boolean condition, String what) {
        if (!condition) {
            throw new AssertionError("[hengst-gametest] FAIL " + what);
        }
    }

    /**
     * Records one HUD pass outside the frame: the waypoint markers (fills in the marker colour outside any module
     * transform) with the label drawn after each, and the first image (the minimap) in GUI pixels.
     */
    private static final class Recorder implements Canvas {
        final int w;
        final int h;
        private final TextRenderer font;
        final List<int[]> markers = new ArrayList<int[]>();
        final List<String> labels = new ArrayList<String>();
        int[] image;
        private int depth;
        private float ox;
        private float oy;
        private float scale = 1.0F;

        Recorder(MinecraftClient mc) {
            int[] size = guiSize();
            w = size[0];
            h = size[1];
            font = mc.textRenderer;
        }

        /** Centre {x, y} of the marker whose label starts with "name (", or null. */
        int[] marker(String name) {
            for (int i = 0; i < markers.size(); i++) {
                String l = labels.get(i);
                if (l != null && l.startsWith(name + " (")) {
                    return markers.get(i);
                }
            }
            return null;
        }

        @Override
        public int width() {
            return w;
        }

        @Override
        public int height() {
            return h;
        }

        @Override
        public int fontHeight() {
            return font.fontHeight;
        }

        @Override
        public int textWidth(String text) {
            return font.getStringWidth(text);
        }

        @Override
        public void fill(int x1, int y1, int x2, int y2, int argb) {
            if (depth == 0 && argb == MARKER_ARGB && Math.abs(x2 - x1) == 4 && Math.abs(y2 - y1) == 4) {
                markers.add(new int[] {(x1 + x2) / 2, (y1 + y2) / 2});
                labels.add(null);
            }
        }

        @Override
        public void text(String text, int x, int y, int argb, boolean shadow) {
            if (depth == 0 && !labels.isEmpty() && labels.get(labels.size() - 1) == null) {
                labels.set(labels.size() - 1, text);
            }
        }

        @Override
        public void pushTransform(float translateX, float translateY, float scale) {
            depth++;
            ox = translateX;
            oy = translateY;
            this.scale = scale;
        }

        @Override
        public void popTransform() {
            depth = Math.max(0, depth - 1);
            ox = 0;
            oy = 0;
            scale = 1.0F;
        }

        @Override
        public void image(DynamicImage img, int x, int y, int iw, int ih) {
            if (image == null) {
                image = new int[] {Math.round(ox + x * scale), Math.round(oy + y * scale), Math.round(iw * scale),
                    Math.round(ih * scale)};
            }
        }
    }
}
