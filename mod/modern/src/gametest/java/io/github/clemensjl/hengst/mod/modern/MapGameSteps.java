package io.github.clemensjl.hengst.mod.modern;

import com.mojang.blaze3d.platform.InputConstants;
import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.files.SafeFiles;
import io.github.clemensjl.hengst.mod.common.map.MinimapModule;
import io.github.clemensjl.hengst.mod.common.map.Waypoint;
import io.github.clemensjl.hengst.mod.common.map.WaypointListScreen;
import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.DynamicImage;
import io.github.clemensjl.hengst.mod.common.platform.MapView;
import io.github.clemensjl.hengst.mod.common.platform.Platform;
import io.github.clemensjl.hengst.mod.common.shots.GalleryScreen;
import io.github.clemensjl.hengst.mod.common.ui.Widget;
import java.awt.image.BufferedImage;
import java.io.ByteArrayOutputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import java.io.UncheckedIOException;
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
import java.util.zip.CRC32;
import java.util.zip.Deflater;
import java.util.zip.DeflaterOutputStream;
import net.fabricmc.fabric.api.client.gametest.v1.TestInput;
import net.fabricmc.fabric.api.client.gametest.v1.context.ClientGameTestContext;
import net.fabricmc.fabric.api.client.gametest.v1.context.TestSingleplayerContext;
import net.minecraft.client.CameraType;
import net.minecraft.client.InactivityFpsLimit;
import net.minecraft.client.KeyMapping;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.core.BlockPos;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * M8 in a single-player world: screenshots (43), waypoints (44), minimap (45). The server lock and the second world
 * are steps of the manual test (docs), not of this class. Every step after the first five prepares its own patch of
 * the flat world ({@link #reset}) and its own feature state, and leaves the patch flat again.
 */
final class MapGameSteps {
    private static final Logger LOGGER = LoggerFactory.getLogger("hengst-gametest");
    private static final int MARKER_RGB = 0x55FFFF;
    private static final int MARKER_ARGB = 0xFF55FFFF;
    private static final int CELL_BG_RGB = 0x202020;
    private static final int LEFT = InputConstants.MOUSE_BUTTON_LEFT;
    private static final String HUGE_PNG = "hengst-43-oversized.png";

    private MapGameSteps() {}

    static void run(ClientGameTestContext ctx, TestSingleplayerContext world, HengstCore core) {
        Platform platform = core.context().platform();
        int[] site = null;
        try {
            surface(ctx, platform);
            image(ctx, platform);
            waypoints(ctx, core, platform);
            minimap(ctx, core);
            gallery(ctx, core, platform);
            site = site(ctx, platform);
            galleryPages(ctx, core, platform);
            markers(ctx, world, core, site);
            waypointFile(ctx, world, core, platform, site);
            minimapColours(ctx, world, core, site);
            minimapDimensions(ctx, world, core, site);
            costs(ctx, world, core, site);
        } finally {
            ctx.runOnClient(mc -> {
                mc.options.setCameraType(CameraType.FIRST_PERSON);
                for (String id : new String[] {"screenshots", "waypoints", "minimap", "zoom", "freelook"}) {
                    core.activeProfile().module(id).setEnabled(false);
                }
                core.applyConfigForTest();
            });
            if (site != null) {
                reset(ctx, world, site);
            }
        }
    }

    private static void surface(ClientGameTestContext ctx, Platform platform) {
        long s = ctx.computeOnClient(mc -> platform.map().surface((int) Math.floor(mc.player.getX()),
                (int) Math.floor(mc.player.getZ())));
        check(s != MapView.UNLOADED, "the column under the player is loaded");
        int y = MapView.y(s);
        double feet = ctx.computeOnClient(mc -> mc.player.getY());
        check(y <= feet + 1 && y >= feet - 8, "the top block is near the player's feet: " + y + " / " + feet);
        long far = ctx.computeOnClient(mc -> platform.map().surface((int) mc.player.getX() + 100_000, 0));
        check(far == MapView.UNLOADED, "a column far away is not loaded and not loaded by the map");
        check(ctx.computeOnClient(mc -> platform.game().dimensionId()).equals("minecraft:overworld"), "dimension id");
        check(ctx.computeOnClient(mc -> platform.game().singleplayerWorld()) != null, "save folder in single player");
        pass("45 surface of loaded columns, 44 dimension and save folder");
    }

    private static void image(ClientGameTestContext ctx, Platform platform) {
        boolean ok = ctx.computeOnClient(mc -> {
            DynamicImage img = platform.createImage(4, 4);
            if (img == null) {
                return false;
            }
            int[] px = new int[16];
            java.util.Arrays.fill(px, 0xFFFF0000);
            img.upload(px);
            img.close();
            img.close();
            return true;
        });
        check(ok, "a texture is made, filled and released twice without error");
        pass("dynamic texture");
    }

    private static void waypoints(ClientGameTestContext ctx, HengstCore core, Platform platform) {
        ctx.runOnClient(mc -> {
            core.activeProfile().module("waypoints").setEnabled(true);
            core.applyConfigForTest();
        });
        ctx.waitTicks(2);
        check(ctx.computeOnClient(mc -> FeatureState.on(44)), "waypoints on");
        int add = ctx.computeOnClient(mc -> keyIndex(core, "waypoints.add"));
        ctx.runOnClient(mc -> {
            core.onFeatureKey(add, true);
            core.onFeatureKey(add, false);
        });
        check(ctx.computeOnClient(mc -> core.waypoints().points().size()) == 1, "a key adds one waypoint");
        ctx.waitTicks(60);
        String folder = ctx.computeOnClient(mc -> platform.game().singleplayerWorld());
        Path file = platform.configDir().resolve("hengst/waypoints")
                .resolve(SafeFiles.hashedName("waypoints", "world\u0000" + folder));
        check(Files.isRegularFile(file), "the list is saved under hengst/waypoints with a hashed name");
        pass("44 add and save");
    }

    private static void minimap(ClientGameTestContext ctx, HengstCore core) {
        ctx.runOnClient(mc -> {
            core.activeProfile().module("minimap").setEnabled(true);
            core.applyConfigForTest();
        });
        ctx.waitTicks(20);
        check(ctx.computeOnClient(mc -> FeatureState.on(45)), "minimap on");
        ctx.takeScreenshot("hengst-45-minimap");
        pass("45 minimap drawn (screenshot hengst-45-minimap for the visual check)");
    }

    private static void gallery(ClientGameTestContext ctx, HengstCore core, Platform platform) {
        ctx.runOnClient(mc -> {
            core.activeProfile().module("screenshots").setEnabled(true);
            core.applyConfigForTest();
        });
        int open = ctx.computeOnClient(mc -> keyIndex(core, "screenshots.open"));
        ctx.runOnClient(mc -> {
            core.onFeatureKey(open, true);
            core.onFeatureKey(open, false);
        });
        ctx.waitForScreen(ModernScreenHost.class);
        ctx.waitTicks(10);
        ctx.takeScreenshot("hengst-43-gallery");
        ctx.setScreen(() -> null);
        ctx.waitForScreen(null);
        Screen after = ctx.computeOnClient(ModernPlatform::currentScreen);
        check(after == null, "the gallery closes");
        pass("43 gallery opens and closes (screenshot hengst-43-gallery for the visual check)");
    }

    // ---- 43: the gallery with real screenshots ----

    /**
     * Three real screenshots by the game's own function into the run folder's screenshots folder, then a PNG of
     * 4097 x 4097 pixels (more than the decoder's 4096 x 4096) written there as the newest file. The gallery shows the
     * oversized file as a placeholder cell only and the real ones as pictures, turns a page (the textures of the page
     * before are released), opens a detail view, Escape back, Escape closes; every texture it made is released.
     */
    private static void galleryPages(ClientGameTestContext ctx, HengstCore core, Platform platform) {
        setEnabled(ctx, core, "screenshots", true);
        Path dir = platform.screenshotsDir();
        check(dir != null, "a screenshots folder in the run folder");
        Path huge = dir.resolve(HUGE_PNG);
        try {
            clearToasts(ctx);
            for (String n : new String[] {"a", "b", "c"}) {
                Path p = ctx.takeScreenshot("hengst-43-real-" + n);
                check(sameDir(p.getParent(), dir), "the game's screenshot lands in the gallery's folder: " + p);
            }
            writeFile(huge, hugePng(4097, 4097));
            // Newest by modification time, so it is the first cell; the real ones follow.
            setModified(huge, System.currentTimeMillis() + 60_000L);
            check(fileSize(huge) < 1_000_000L, "the oversized PNG stays small on disk: " + fileSize(huge) + " bytes");

            openByKey(ctx, core, "screenshots.open");
            waitUntil(ctx, mc -> {
                GalleryScreen g = gallery(mc);
                return field(g, "shots") != null && slotDone(g, 0) && slotDone(g, 1);
            }, 30_000, "the gallery lists the folder and decodes the first two cells");
            Object[] first = ctx.computeOnClient(mc -> {
                GalleryScreen g = gallery(mc);
                List<?> shots = (List<?>) field(g, "shots");
                DynamicImage[] thumbs = (DynamicImage[]) field(g, "thumbs");
                boolean[] broken = (boolean[]) field(g, "broken");
                return new Object[] {((io.github.clemensjl.hengst.mod.common.shots.ScreenshotLibrary.Shot) shots.get(0))
                        .name(), thumbs[0], broken[0], thumbs[1], broken[1], shots.size(), field(g, "perPage"),
                    g.cellOf(0), g.cellOf(1), mc.getWindow().getGuiScaledWidth()};
            });
            check(HUGE_PNG.equals(first[0]), "the oversized PNG is the newest cell, got " + first[0]);
            check(first[1] == null && (Boolean) first[2], "the oversized PNG gets no texture, only the placeholder");
            check(first[3] != null && !(Boolean) first[4], "a real screenshot gets a texture");
            int total = (Integer) first[5];
            int perPage = (Integer) first[6];
            int[] cell0 = (int[]) first[7];
            int[] cell1 = (int[]) first[8];
            int guiW = (Integer) first[9];
            ctx.waitTicks(3);
            BufferedImage img = shot(ctx, "hengst-43-gallery-placeholder");
            double s = img.getWidth() / (double) guiW;
            double bg0 = share(img, cell0, s, CELL_BG_RGB, 6);
            double bg1 = share(img, cell1, s, CELL_BG_RGB, 6);
            check(bg0 > 0.7, "the oversized cell is the empty placeholder (cell background " + pct(bg0) + ")");
            check(bg1 < 0.5, "the real screenshot is drawn in its cell (cell background " + pct(bg1) + ")");
            pass("43 a PNG over 4096 x 4096 pixels shows only the placeholder, real screenshots show their picture"
                    + " (pixels: " + pct(bg0) + " / " + pct(bg1) + " cell background)");

            if (total > perPage) {
                waitUntil(ctx, mc -> pageDone(gallery(mc)), 30_000, "every cell of the first page decoded");
                List<DynamicImage> page0 = ctx.computeOnClient(mc -> images(gallery(mc)));
                check(!page0.isEmpty(), "textures on the first page");
                ctx.getInput().pressKey(InputConstants.KEY_RIGHT);
                ctx.waitTicks(2);
                check(ctx.computeOnClient(mc -> (Integer) field(gallery(mc), "page")) == 1, "the right arrow turns the page");
                check(ctx.computeOnClient(mc -> closedAll(page0)), "the first page's " + page0.size()
                        + " textures are released when the page turns");
                pass("43 the next page; the textures of the page before are released (" + page0.size() + ")");
            } else {
                LOGGER.warn("[hengst-gametest] OPEN 43 page turn: only {} screenshots for {} cells per page", total,
                        perPage);
            }

            waitUntil(ctx, mc -> slotDone(gallery(mc), 0), 30_000, "the first cell of this page decoded");
            int[] cell = ctx.computeOnClient(mc -> gallery(mc).cellOf(0));
            clickGui(ctx, cell[0] + cell[2] / 2, cell[1] + cell[3] / 2);
            check(ctx.computeOnClient(mc -> (Integer) field(gallery(mc), "detail")) >= 0, "a click opens the detail view");
            waitUntil(ctx, mc -> field(gallery(mc), "detailImage") != null || (Boolean) field(gallery(mc), "detailBroken"),
                    30_000, "the detail picture decoded");
            DynamicImage detail = ctx.computeOnClient(mc -> (DynamicImage) field(gallery(mc), "detailImage"));
            List<DynamicImage> page = ctx.computeOnClient(mc -> images(gallery(mc)));
            ctx.waitTicks(2);
            shot(ctx, "hengst-43-gallery-detail");
            ctx.getInput().pressKey(InputConstants.KEY_ESCAPE);
            ctx.waitTicks(2);
            check(ctx.computeOnClient(mc -> ModernPlatform.currentScreen(mc) instanceof ModernScreenHost),
                    "Escape in the detail view goes back to the grid");
            check(ctx.computeOnClient(mc -> (Integer) field(gallery(mc), "detail")) == -1, "the grid again");
            if (detail != null) {
                check(ctx.computeOnClient(mc -> !((ModernImage) detail).open()), "the detail texture is released");
            }
            GalleryScreen g = ctx.computeOnClient(MapGameSteps::gallery);
            ctx.getInput().pressKey(InputConstants.KEY_ESCAPE);
            ctx.waitForScreen(null);
            check(ctx.computeOnClient(ModernPlatform::currentScreen) == null, "Escape closes the gallery");
            check(ctx.computeOnClient(mc -> (Boolean) field(g, "released")), "the gallery released itself");
            check(ctx.computeOnClient(mc -> closedAll(page)), "every thumbnail texture is released on close ("
                    + page.size() + ")");
            pass("43 detail view, Escape back, Escape closes; " + (detail == null ? "no detail texture" : "detail and ")
                    + page.size() + " thumbnail textures released");
        } finally {
            ctx.runOnClient(mc -> {
                if (ModernPlatform.currentScreen(mc) instanceof ModernScreenHost) {
                    closeScreen(mc);
                }
            });
            deleteQuietly(huge);
            setEnabled(ctx, core, "screenshots", false);
        }
    }

    private static GalleryScreen gallery(Minecraft mc) {
        Screen s = ModernPlatform.currentScreen(mc);
        check(s instanceof ModernScreenHost, "the gallery is open, got " + s);
        Object screen = field(field(s, "ui"), "screen");
        check(screen instanceof GalleryScreen, "the open screen is the gallery, got " + screen);
        return (GalleryScreen) screen;
    }

    /** Client thread: the cell has its texture or is marked as not decodable. */
    private static boolean slotDone(GalleryScreen g, int i) {
        DynamicImage[] thumbs = (DynamicImage[]) field(g, "thumbs");
        boolean[] broken = (boolean[]) field(g, "broken");
        return i < thumbs.length && (thumbs[i] != null || broken[i]);
    }

    private static boolean pageDone(GalleryScreen g) {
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

    private static List<DynamicImage> images(GalleryScreen g) {
        List<DynamicImage> out = new ArrayList<>();
        for (DynamicImage d : (DynamicImage[]) field(g, "thumbs")) {
            if (d != null) {
                out.add(d);
            }
        }
        return out;
    }

    private static boolean closedAll(List<DynamicImage> images) {
        for (DynamicImage d : images) {
            if (((ModernImage) d).open()) {
                return false;
            }
        }
        return true;
    }

    // ---- 44: markers in every camera, rename, hide, remove ----

    /**
     * Two waypoints on the line the player looks along: A 16 blocks ahead (south), B 16 blocks behind. First person
     * draws A under the crosshair, not B; third person from behind A; from the front B, not A; freelook keeps A while the
     * player turns away; with zoom held A moves outward from the centre by the ratio of the two field-of-view tangents.
     * Then through the list screen with real clicks: rename A, hide it (its marker is gone), remove B.
     */
    private static void markers(ClientGameTestContext ctx, TestSingleplayerContext world, HengstCore core, int[] s) {
        reset(ctx, world, s);
        setEnabled(ctx, core, "minimap", false);
        setEnabled(ctx, core, "waypoints", true);
        setOption(ctx, core, "waypoints", "names", true);
        setOption(ctx, core, "waypoints", "distance", true);
        twoPoints(ctx, world, core, s);
        TestInput input = ctx.getInput();
        KeyMapping freelook = null;
        KeyMapping zoom = null;
        try {
            // First person.
            ctx.runOnClient(mc -> mc.options.setCameraType(CameraType.FIRST_PERSON));
            ctx.waitTicks(3);
            float fov1 = ctx.computeOnClient(mc -> ModernMap.fov(ModernCamera.lastWorldFov()));
            Recorder r1 = markerShot(ctx, core, "hengst-44-marker-first-person", "Waypoint 1", "Waypoint 2");
            int[] a1 = r1.marker("Waypoint 1");
            check(Math.abs(a1[0] - r1.w / 2) <= 2, "first person: A under the crosshair horizontally, x " + a1[0]);
            int off1 = a1[1] - r1.h / 2;
            double want1 = (r1.h / 2.0) / Math.tan(Math.toRadians(fov1) / 2) * 1.12 / 16.0;
            check(Math.abs(off1 - want1) <= 2.5, "first person: A " + off1 + " GUI px below the centre, projected "
                    + String.format(Locale.ROOT, "%.1f", want1));
            pass("44 marker in first person: A drawn at its projected spot (pixels), B behind the camera not drawn");

            // Third person, from behind and from the front.
            ctx.runOnClient(mc -> mc.options.setCameraType(CameraType.THIRD_PERSON_BACK));
            ctx.waitTicks(3);
            Recorder rb = markerShot(ctx, core, "hengst-44-marker-third-back", "Waypoint 1", "Waypoint 2");
            int[] ab = rb.marker("Waypoint 1");
            check(Math.abs(ab[0] - rb.w / 2) <= 3, "third person back: A near the centre, x " + ab[0]);
            check(ab[1] >= rb.h / 2 && ab[1] <= a1[1] + 1, "third person back: A farther away, so nearer the centre: "
                    + ab[1] + " (first person " + a1[1] + ")");
            ctx.runOnClient(mc -> mc.options.setCameraType(CameraType.THIRD_PERSON_FRONT));
            ctx.waitTicks(3);
            Recorder rf = markerShot(ctx, core, "hengst-44-marker-third-front", "Waypoint 2", "Waypoint 1");
            int[] bf = rf.marker("Waypoint 2");
            check(Math.abs(bf[0] - rf.w / 2) <= 3, "third person front: B near the centre, x " + bf[0]);
            ctx.runOnClient(mc -> mc.options.setCameraType(CameraType.FIRST_PERSON));
            ctx.waitTicks(3);
            pass("44 marker in third person: from behind A, from the front B (pixels)");

            // Freelook: the camera keeps looking at A while the player turns away.
            freelook = bindKey(ctx, "key.hengst.freelook.hold", InputConstants.KEY_U);
            setEnabled(ctx, core, "freelook", true);
            input.holdKey(freelook);
            ctx.waitTicks(3);
            check(ctx.computeOnClient(mc -> mc.options.getCameraType()) == CameraType.THIRD_PERSON_BACK,
                    "freelook switches to third person");
            face(ctx, 90f);
            ctx.waitTicks(2);
            Recorder rl = markerShot(ctx, core, "hengst-44-marker-freelook", "Waypoint 1", "Waypoint 2");
            int[] al = rl.marker("Waypoint 1");
            check(Math.abs(al[0] - rl.w / 2) <= 3, "freelook: A stays at the centre while the player looks west, x "
                    + al[0]);
            input.releaseKey(freelook);
            ctx.waitTicks(3);
            unbindKey(ctx, freelook);
            freelook = null;
            setEnabled(ctx, core, "freelook", false);
            face(ctx, 0f);
            pass("44 marker with freelook: follows the camera, not the player (pixels)");

            // Zoom: a quarter of the FOV, the marker moves outward by tan(fov/2) / tan(zoomed/2).
            zoom = bindKey(ctx, "key.hengst.zoom.hold", InputConstants.KEY_J);
            setEnabled(ctx, core, "zoom", true);
            input.holdKey(zoom);
            ctx.waitTicks(3);
            float fovZ = ctx.computeOnClient(mc -> ModernMap.fov(ModernCamera.lastWorldFov()));
            check(fovZ < fov1 - 1f, "zoom narrows the FOV: " + fovZ + " from " + fov1);
            Recorder rz = markerShot(ctx, core, "hengst-44-marker-zoom", "Waypoint 1", "Waypoint 2");
            int[] az = rz.marker("Waypoint 1");
            int offZ = az[1] - rz.h / 2;
            double ratio = Math.tan(Math.toRadians(fov1) / 2) / Math.tan(Math.toRadians(fovZ) / 2);
            check(Math.abs(az[0] - rz.w / 2) <= 2 && az[1] < rz.h, "zoom: A on the screen under the crosshair " + az[0]
                    + "," + az[1]);
            check(off1 > 0 && Math.abs(offZ / (double) off1 - ratio) <= 0.2 * ratio, "zoom: A moves outward with the"
                    + " FOV, offset " + off1 + " -> " + offZ + ", expected ratio " + String.format(Locale.ROOT, "%.2f", ratio));
            input.releaseKey(zoom);
            ctx.waitTicks(3);
            unbindKey(ctx, zoom);
            zoom = null;
            setEnabled(ctx, core, "zoom", false);
            pass("44 marker with zoom held: offset " + off1 + " -> " + offZ + " GUI px, as the FOV ratio "
                    + String.format(Locale.ROOT, "%.2f", ratio) + " (pixels)");

            // The list: rename A, hide it, remove B, with real clicks and keys.
            openByKey(ctx, core, "waypoints.list");
            ctx.waitTicks(2);
            clickButton(ctx, 0, 1); // row 0: remove, rename, hide
            for (int i = 0; i < 16; i++) {
                input.pressKey(InputConstants.KEY_BACKSPACE);
            }
            input.typeChars("Home");
            input.pressKey(InputConstants.KEY_RETURN);
            ctx.waitTicks(2);
            check("Home".equals(ctx.computeOnClient(mc -> core.waypoints().points().get(0).name())), "renamed to Home");
            clickButton(ctx, 0, 2);
            check(!ctx.computeOnClient(mc -> core.waypoints().points().get(0).visible()), "Hide hides A");
            input.pressKey(InputConstants.KEY_ESCAPE);
            ctx.waitForScreen(null);
            ctx.waitTicks(3);
            clearToasts(ctx);
            ctx.runOnClient(HengstClientGameTest::clearChat);
            Recorder rh = record(ctx, core);
            check(rh.marker("Home") == null && rh.marker("Waypoint 1") == null, "no marker for the hidden point: "
                    + rh.labels);
            BufferedImage hidden = shot(ctx, "hengst-44-marker-hidden");
            int left = markerPixels(hidden, rh.w, a1);
            int area = markerArea(hidden, rh.w);
            check(left <= area / 8, "the hidden marker is gone from the screen: " + left + " of " + area + " pixels");
            pass("44 rename and hide through the list (the hidden marker is gone, pixels)");

            openByKey(ctx, core, "waypoints.list");
            ctx.waitTicks(2);
            clickButton(ctx, 1, 0);
            check(ctx.computeOnClient(mc -> core.waypoints().points().size()) == 2, "the first click only asks");
            clickButton(ctx, 1, 0);
            List<String> left2 = ctx.computeOnClient(mc -> names(core));
            check(left2.equals(Arrays.asList("Home")), "the second click removes B: " + left2);
            input.pressKey(InputConstants.KEY_ESCAPE);
            ctx.waitForScreen(null);
            pass("44 remove through the list (a second click confirms)");
        } finally {
            if (freelook != null) {
                input.releaseKey(freelook);
                unbindKey(ctx, freelook);
            }
            if (zoom != null) {
                input.releaseKey(zoom);
                unbindKey(ctx, zoom);
            }
            ctx.runOnClient(mc -> {
                if (ModernPlatform.currentScreen(mc) instanceof ModernScreenHost) {
                    closeScreen(mc);
                }
                mc.options.setCameraType(CameraType.FIRST_PERSON);
                core.activeProfile().module("freelook").setEnabled(false);
                core.activeProfile().module("zoom").setEnabled(false);
                core.applyConfigForTest();
            });
            clearPoints(ctx, core);
            setEnabled(ctx, core, "waypoints", false);
        }
    }

    /** Client thread: closes the open screen (26.1 moved setScreen to the GUI). */
    private static void closeScreen(Minecraft mc) {
        //? if >=26.1 {
        mc.gui.setScreen(null);
        //?} else {
        /*mc.setScreen(null);
        *///?}
    }

    /** Waypoint 1 sixteen blocks south of the site's centre, Waypoint 2 sixteen blocks north; the player back between. */
    private static void twoPoints(ClientGameTestContext ctx, TestSingleplayerContext world, HengstCore core, int[] s) {
        // The store loads after the gate opens; adding or clearing before that would race the load.
        waitUntil(ctx, mc -> field(core.waypoints(), "key") != null && !(Boolean) field(core.waypoints(), "loading"),
                10_000, "the waypoint store of this world loaded");
        clearPoints(ctx, core);
        int add = ctx.computeOnClient(mc -> keyIndex(core, "waypoints.add"));
        for (int dz : new int[] {16, -16}) {
            tp(ctx, world, s[0] + 0.5, s[1] + 1, s[2] + dz + 0.5, 0f);
            ctx.runOnClient(mc -> {
                core.onFeatureKey(add, true);
                core.onFeatureKey(add, false);
            });
        }
        tp(ctx, world, s[0] + 0.5, s[1] + 1, s[2] + 0.5, 0f);
        List<Waypoint> pts = ctx.computeOnClient(mc -> new ArrayList<>(core.waypoints().points()));
        check(pts.size() == 2, "two waypoints added, got " + pts.size());
        check(pts.get(0).x() == s[0] && pts.get(0).y() == s[1] + 1 && pts.get(0).z() == s[2] + 16
                && pts.get(1).z() == s[2] - 16, "the points are where the player stood");
    }

    /** Records the HUD, checks the marker {@code want} is drawn and {@code notWanted} is not, and finds it in pixels. */
    private static Recorder markerShot(ClientGameTestContext ctx, HengstCore core, String name, String want,
            String notWanted) {
        clearToasts(ctx);
        ctx.runOnClient(HengstClientGameTest::clearChat);
        ctx.waitTicks(2);
        Recorder r = record(ctx, core);
        int[] m = r.marker(want);
        check(m != null, name + ": marker " + want + " drawn, labels " + r.labels);
        check(r.marker(notWanted) == null, name + ": no marker for " + notWanted + ", labels " + r.labels);
        BufferedImage img = shot(ctx, name);
        int n = markerPixels(img, r.w, m);
        int area = markerArea(img, r.w);
        check(n >= area / 2, name + ": marker pixels on the screen " + n + " of " + area);
        return r;
    }

    private static void clickButton(ClientGameTestContext ctx, int row, int which) {
        int[] b = ctx.computeOnClient(mc -> {
            Screen s = ModernPlatform.currentScreen(mc);
            Object screen = field(field(s, "ui"), "screen");
            check(screen instanceof WaypointListScreen, "the waypoint list is open, got " + screen);
            List<?> widgets = (List<?>) field(screen, "widgets");
            int i = row * 3 + which;
            check(i < widgets.size(), "button " + i + " of " + widgets.size());
            Widget w = (Widget) widgets.get(i);
            return new int[] {w.x + w.w / 2, w.y + w.h / 2};
        });
        clickGui(ctx, b[0], b[1]);
        ctx.waitTicks(2);
    }

    // ---- 44: the file ----

    /**
     * The list file under config/hengst/waypoints of the run folder: a hashed name, no world folder or server name in
     * it; the list loads again after the store is reloaded (gate off and on); a damaged file is moved to .broken-* with
     * its bytes, and no file is overwritten.
     */
    private static void waypointFile(ClientGameTestContext ctx, TestSingleplayerContext world, HengstCore core,
            Platform platform, int[] s) {
        reset(ctx, world, s);
        setEnabled(ctx, core, "waypoints", true);
        twoPoints(ctx, world, core, s);
        ctx.runOnClient(mc -> core.waypoints().rename(0, "Home"));
        String folder = ctx.computeOnClient(mc -> platform.game().singleplayerWorld());
        Path dir = platform.configDir().resolve("hengst/waypoints");
        Path file = dir.resolve(SafeFiles.hashedName("waypoints", "world\u0000" + folder));
        Path moved = null;
        try {
            waitUntil(ctx, mc -> readText(file).contains("Home"), 10_000, "the renamed list saved");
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

            List<String> before = ctx.computeOnClient(mc -> describe(core));
            setEnabled(ctx, core, "waypoints", false);
            check(ctx.computeOnClient(mc -> core.waypoints().points().isEmpty()), "the list is empty while off");
            setEnabled(ctx, core, "waypoints", true);
            waitUntil(ctx, mc -> core.waypoints().points().size() == before.size(), 10_000, "the list loads again");
            List<String> after = ctx.computeOnClient(mc -> describe(core));
            check(after.equals(before), "the reloaded list equals the saved one: " + before + " / " + after);
            pass("44 the list loads again after a reload of the store: " + after);

            setEnabled(ctx, core, "waypoints", false);
            ctx.waitTicks(20); // the save of the gate change has run on the file thread
            Map<Path, byte[]> older = brokenCopies(file);
            byte[] garbage = "{\"points\": [ this is not json \u0001".getBytes(StandardCharsets.UTF_8);
            writeFile(file, garbage);
            setEnabled(ctx, core, "waypoints", true);
            waitUntil(ctx, mc -> brokenCopies(file).size() > older.size(), 10_000, "the damaged file moved aside");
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
            check(ctx.computeOnClient(mc -> core.waypoints().points().isEmpty() && !core.waypoints().readOnly()),
                    "the list starts empty and can be saved");
            for (Map.Entry<Path, byte[]> e : older.entrySet()) {
                check(Arrays.equals(e.getValue(), now.get(e.getKey())), "an older broken copy is unchanged: " + e.getKey());
            }
            int add = ctx.computeOnClient(mc -> keyIndex(core, "waypoints.add"));
            ctx.runOnClient(mc -> {
                core.onFeatureKey(add, true);
                core.onFeatureKey(add, false);
            });
            waitUntil(ctx, mc -> readText(file).contains("Waypoint 1"), 10_000, "a new list saved after the damage");
            check(Arrays.equals(readBytes(moved), garbage), "the broken copy is still unchanged after the next save");
            pass("44 a damaged file is renamed to " + moved.getFileName() + " with its bytes; no file overwritten");
        } finally {
            clearPoints(ctx, core);
            setEnabled(ctx, core, "waypoints", false);
            if (moved != null) {
                deleteQuietly(moved);
            }
        }
    }

    /** Every file next to {@code file} named like its broken copies, with its bytes. */
    private static Map<Path, byte[]> brokenCopies(Path file) {
        Map<Path, byte[]> out = new HashMap<>();
        String prefix = file.getFileName() + ".broken-";
        try (DirectoryStream<Path> ds = Files.newDirectoryStream(file.getParent())) {
            for (Path p : ds) {
                if (p.getFileName().toString().startsWith(prefix)) {
                    out.put(p, Files.readAllBytes(p));
                }
            }
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
        return out;
    }

    private static List<String> describe(HengstCore core) {
        List<String> out = new ArrayList<>();
        for (Waypoint w : core.waypoints().points()) {
            out.add(w.name() + "@" + w.x() + "," + w.y() + "," + w.z() + "," + w.dimension() + "," + w.visible());
        }
        return out;
    }

    // ---- 45: colours, shading, moving, dimensions ----

    /**
     * Blocks of known map colour east (gold, with a raised strip) and west (red wool) of the player, minimap size 128
     * (one GUI pixel per block): each sampled block's pixel is its map colour shaded as the game's maps do (flat 220,
     * higher than the block to the north 255, lower 180), in the module's picture and on the screen. Moving 8 blocks east
     * shifts the picture 8 pixels west. Under a closed roof (a cave with a gold floor) the map shows the roof.
     */
    private static void minimapColours(ClientGameTestContext ctx, TestSingleplayerContext world, HengstCore core,
            int[] s) {
        int x = s[0];
        int g = s[1];
        int z = s[2];
        reset(ctx, world, s);
        setEnabled(ctx, core, "waypoints", false);
        command(world, fill(x + 4, g, z - 5, x + 14, g, z + 5, "minecraft:gold_block"));
        command(world, fill(x + 4, g + 1, z + 1, x + 14, g + 1, z + 2, "minecraft:gold_block"));
        command(world, fill(x - 14, g, z - 5, x - 4, g, z + 5, "minecraft:red_wool"));
        setOption(ctx, core, "minimap", "size", 128);
        setEnabled(ctx, core, "minimap", true);
        try {
            ctx.waitTicks(2 * MinimapModule.TICKS_PER_SCAN + 5);
            // {block x, block z, top y, shade}
            int[][] cases = {
                {x + 9, z - 3, g, 220},      // gold, flat
                {x + 9, z + 1, g + 1, 255},  // the strip's first row: higher than the block to the north
                {x + 9, z + 2, g + 1, 220},  // the strip's second row: as high as the one to the north
                {x + 9, z + 3, g, 180},      // south of the strip: lower than the block to the north
                {x - 9, z - 3, g, 220},      // red wool, flat
                {x + 2, z - 8, g, 220},      // grass, flat
            };
            String seen = sample(ctx, core, cases, "hengst-45-minimap-colours", x, z);
            pass("45 minimap colours and shading: map colour x 220 flat, 255 a step up, 180 a step down (" + seen + ")");

            tp(ctx, world, x + 8.5, g + 1, z + 0.5, 0f);
            ctx.waitTicks(2 * MinimapModule.TICKS_PER_SCAN + 5);
            MinimapModule map = (MinimapModule) core.registry().byId("minimap");
            int cx = ctx.computeOnClient(mc -> (Integer) field(map, "centreX"));
            check(cx == x + 8, "the map's centre follows the player: " + cx);
            sample(ctx, core, cases, "hengst-45-minimap-moved", x + 8, z);
            pass("45 moving 8 blocks east shifts the picture 8 pixels west");

            // A closed cave: stone walls, a gold floor, a grass roof; the overworld map shows the roof.
            reset(ctx, world, s);
            command(world, fill(x - 4, g + 1, z - 4, x + 4, g + 5, z + 4, "minecraft:stone") + " hollow");
            command(world, fill(x - 3, g + 1, z - 3, x + 3, g + 1, z + 3, "minecraft:gold_block"));
            command(world, fill(x - 4, g + 5, z - 4, x + 4, g + 5, z + 4, "minecraft:grass_block"));
            tp(ctx, world, x + 0.5, g + 2, z + 0.5, 0f);
            ctx.waitTicks(2 * MinimapModule.TICKS_PER_SCAN + 5);
            long top = ctx.computeOnClient(mc -> core.context().platform().map().surface(x + 2, z + 2));
            check(top != MapView.UNLOADED && MapView.y(top) == g + 5, "the column in the cave maps the roof at "
                    + (g + 5) + ", got " + (top == MapView.UNLOADED ? "unloaded" : MapView.y(top)));
            int gold = ctx.computeOnClient(mc -> shade(colour(mc, x + 2, g + 1, z + 2), 220));
            int[][] cave = {{x + 2, z + 2, g + 5, 220}, {x - 2, z + 2, g + 5, 220}};
            sample(ctx, core, cave, "hengst-45-minimap-cave", x, z);
            int[] px = (int[]) ctx.computeOnClient(mc -> field(map, "pixels"));
            check(px[index(2, 2)] != gold, "the cave floor (gold) is not on the map");
            pass("45 overworld: in a closed cave the map shows the surface, never the cave floor");
        } finally {
            setEnabled(ctx, core, "minimap", false);
            reset(ctx, world, s);
        }
    }

    /**
     * Each case's block in the module's picture (exact) and on the screen (within 12 per channel): its map colour,
     * shaded. {@code cx, cz}: the player's block, the picture's centre. Returns what was seen, for the log.
     */
    private static String sample(ClientGameTestContext ctx, HengstCore core, int[][] cases, String name, int cx,
            int cz) {
        MinimapModule map = (MinimapModule) core.registry().byId("minimap");
        clearToasts(ctx);
        ctx.runOnClient(HengstClientGameTest::clearChat);
        ctx.waitTicks(2);
        Recorder r = record(ctx, core);
        check(r.image != null && r.image[2] == MinimapModule.SIZE && r.image[3] == MinimapModule.SIZE,
                "the minimap is drawn 128 x 128 GUI pixels: " + Arrays.toString(r.image));
        int[] expected = new int[cases.length];
        int[] state = ctx.computeOnClient(mc -> {
            check((Integer) field(map, "centreX") == cx && (Integer) field(map, "centreZ") == cz, "map centre");
            int[] px = (int[]) field(map, "pixels");
            int[] out = new int[cases.length];
            for (int k = 0; k < cases.length; k++) {
                int[] c = cases[k];
                expected[k] = shade(colour(mc, c[0], c[2], c[1]), c[3]);
                out[k] = px[index(c[0] - cx, c[1] - cz)];
            }
            return out;
        });
        BufferedImage img = shot(ctx, name);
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
     * Overworld to the Nether by command: an obsidian room with a gold floor below the Nether's roof; the map shows the
     * room's floor at the player's level, not the roof. Back to the overworld, the map shows the surface again.
     */
    private static void minimapDimensions(ClientGameTestContext ctx, TestSingleplayerContext world, HengstCore core,
            int[] s) {
        int x = s[0];
        int g = s[1];
        int z = s[2];
        Platform platform = core.context().platform();
        reset(ctx, world, s);
        setOption(ctx, core, "minimap", "size", 128);
        setEnabled(ctx, core, "minimap", true);
        command(world, "effect give @p minecraft:resistance 120 4 true");
        command(world, "effect give @p minecraft:fire_resistance 120 0 true");
        String nether = "execute in minecraft:the_nether run ";
        int fy = 64;
        try {
            command(world, nether + "tp @p " + (x + 0.5) + " " + (fy + 1) + " " + (z + 0.5));
            waitUntil(ctx, mc -> "minecraft:the_nether".equals(platform.game().dimensionId()), 20_000, "in the Nether");
            ctx.waitTicks(60); // the server generates and loads the chunks around the player before the fill
            command(world, nether + fill(x - 6, fy, z - 6, x + 6, fy + 6, z + 6, "minecraft:obsidian") + " hollow");
            command(world, nether + fill(x - 5, fy, z - 5, x + 5, fy, z + 5, "minecraft:gold_block"));
            command(world, nether + "tp @p " + (x + 0.5) + " " + (fy + 1) + " " + (z + 0.5) + " 0 0");
            ctx.waitTicks(2 * MinimapModule.TICKS_PER_SCAN + 10);
            long col = ctx.computeOnClient(mc -> platform.map().surface(x + 3, z + 3));
            check(col != MapView.UNLOADED && MapView.y(col) == fy, "the Nether column maps the floor at the player's"
                    + " level " + fy + ", got " + (col == MapView.UNLOADED ? "unloaded" : MapView.y(col)));
            int[][] floor = {{x + 3, z + 3, fy, 220}, {x - 3, z - 3, fy, 220}};
            String seen = sample(ctx, core, floor, "hengst-45-minimap-nether", x, z);
            pass("45 dimension change to the Nether: the map shows the room's floor at the player's level, not the"
                    + " roof (" + seen + ")");
            command(world, nether + fill(x - 6, fy, z - 6, x + 6, fy + 6, z + 6, "minecraft:air"));
        } finally {
            command(world, "execute in minecraft:overworld run tp @p " + (x + 0.5) + " " + (g + 1) + " " + (z + 0.5)
                    + " 0 0");
            waitUntil(ctx, mc -> "minecraft:overworld".equals(platform.game().dimensionId()), 20_000,
                    "back in the overworld");
            command(world, "effect clear @p");
            ctx.waitTicks(2 * MinimapModule.TICKS_PER_SCAN + 10);
        }
        try {
            int[][] grass = {{x + 3, z - 6, g, 220}};
            sample(ctx, core, grass, "hengst-45-minimap-overworld-again", x, z);
            pass("45 back in the overworld: the surface again");
        } finally {
            setEnabled(ctx, core, "minimap", false);
        }
    }

    private static int index(int dx, int dz) {
        return (dz + MinimapModule.SIZE / 2) * MinimapModule.SIZE + dx + MinimapModule.SIZE / 2;
    }

    /** Client thread: the map colour of the block, as the game's maps and the minimap read it. */
    private static int colour(Minecraft mc, int x, int y, int z) {
        BlockPos pos = new BlockPos(x, y, z);
        return mc.level.getBlockState(pos).getMapColor(mc.level, pos).col;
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
     * Reported like the other cost steps: the frame interval with the minimap and one marker on against both off, the
     * minimap's own time per frame and the hook time with the marker (the cost case's per-module timer), and the
     * allocation window (the core's frame call allocates nothing).
     */
    private static void costs(ClientGameTestContext ctx, TestSingleplayerContext world, HengstCore core, int[] s) {
        reset(ctx, world, s);
        // The catalog's cost modules and any other HUD module on now: all off for the case, as they were afterwards.
        String[] all = ctx.computeOnClient(mc -> {
            List<String> ids = new ArrayList<>(Arrays.asList(HengstClientGameTest.ALL_IDS));
            for (io.github.clemensjl.hengst.mod.common.hud.HudModule m : core.renderer().activeModules()) {
                if (!ids.contains(m.id()) && !"minimap".equals(m.id())) {
                    ids.add(m.id());
                }
            }
            return ids.toArray(new String[0]);
        });
        boolean[] was = ctx.computeOnClient(mc -> {
            boolean[] out = new boolean[all.length];
            for (int i = 0; i < all.length; i++) {
                out[i] = core.activeProfile().module(all[i]).enabled();
            }
            return out;
        });
        InactivityFpsLimit inactivity = ctx.computeOnClient(mc -> mc.options.inactivityFpsLimit().get());
        ctx.runOnClient(mc -> {
            mc.options.inactivityFpsLimit().set(InactivityFpsLimit.MINIMIZED);
            core.renderer().setRenderTimes(HengstClientGameTest.COST_TIMES);
        });
        try {
            HengstClientGameTest.enableOnly(ctx, core, all, new String[0]);
            setEnabled(ctx, core, "minimap", false);
            setEnabled(ctx, core, "waypoints", false);
            ctx.waitTicks(5);
            long[] off = HengstClientGameTest.frameWindow(ctx);
            setEnabled(ctx, core, "waypoints", true);
            twoPoints(ctx, world, core, s);
            setOption(ctx, core, "minimap", "size", 128);
            setEnabled(ctx, core, "minimap", true);
            ctx.waitTicks(2 * MinimapModule.TICKS_PER_SCAN + 5);
            Recorder r = record(ctx, core);
            check(r.marker("Waypoint 1") != null && r.image != null, "minimap and marker drawn for the cost case");
            long[] on = HengstClientGameTest.frameWindow(ctx);
            long[] res = new long[1];
            String[] minimap = {"minimap"};
            long[] c = HengstClientGameTest.costCase(ctx, core, "minimap+markers", minimap, minimap, "minimap", res);
            LOGGER.info("[hengst-gametest] COST minimap median {} ns (its own time per frame, 128 x 128 picture, the"
                    + " waypoint markers drawn after it in the hook time of the line above)", c[1]);
            LOGGER.info("[hengst-gametest] COST minimap+markers frame interval (reported, not judged; whole frames,"
                    + " the game's work included): median off {} ns, on {} ns, difference {} ns; bytes per frame on"
                    + " the client thread off {}, on {}", off[0], on[0], on[0] - off[0], off[1], on[1]);
            HengstClientGameTest.allocationWindow(ctx, core, minimap, "minimap and waypoint markers on");
            pass("45/44 cost measured: minimap " + c[1] + " ns per frame, frame interval " + off[0] + " -> " + on[0]
                    + " ns (reported, not judged); the core's frame call allocates nothing");
        } finally {
            ctx.runOnClient(mc -> {
                mc.options.inactivityFpsLimit().set(inactivity);
                core.renderer().setRenderTimes(null);
                for (int i = 0; i < all.length; i++) {
                    core.activeProfile().module(all[i]).setEnabled(was[i]);
                }
                core.activeProfile().module("minimap").setEnabled(false);
                core.applyConfigForTest();
            });
            clearPoints(ctx, core);
            setEnabled(ctx, core, "waypoints", false);
        }
    }

    // ---- the world and the input ----

    /** The player's block and the ground under it: {x, ground y, z}; the steps build around it. */
    private static int[] site(ClientGameTestContext ctx, Platform platform) {
        return ctx.computeOnClient(mc -> {
            int x = (int) Math.floor(mc.player.getX());
            int z = (int) Math.floor(mc.player.getZ());
            long s = platform.map().surface(x, z);
            check(s != MapView.UNLOADED, "the site under the player is loaded");
            return new int[] {x, MapView.y(s), z};
        });
    }

    /** The site flat and empty again (grass at ground level, air above), the player on its centre looking south. */
    private static void reset(ClientGameTestContext ctx, TestSingleplayerContext world, int[] s) {
        int x = s[0];
        int g = s[1];
        int z = s[2];
        command(world, fill(x - 20, g + 1, z - 24, x + 20, g + 8, z + 24, "minecraft:air"));
        command(world, fill(x - 20, g, z - 24, x + 20, g, z + 24, "minecraft:grass_block"));
        command(world, "execute at @p run kill @e[type=!minecraft:player,distance=..48]");
        tp(ctx, world, x + 0.5, g + 1, z + 0.5, 0f);
    }

    private static String fill(int x1, int y1, int z1, int x2, int y2, int z2, String block) {
        return "fill " + x1 + " " + y1 + " " + z1 + " " + x2 + " " + y2 + " " + z2 + " " + block;
    }

    private static void tp(ClientGameTestContext ctx, TestSingleplayerContext world, double x, int y, double z,
            float yaw) {
        command(world, String.format(Locale.ROOT, "tp @p %.2f %d %.2f %.1f 0", x, y, z, yaw));
        ctx.waitTicks(3);
        ctx.runOnClient(mc -> {
            mc.player.setYRot(yaw);
            mc.player.yRotO = yaw;
            mc.player.setXRot(0f);
            mc.player.xRotO = 0f;
        });
        ctx.waitTicks(2);
    }

    private static void openByKey(ClientGameTestContext ctx, HengstCore core, String key) {
        int i = ctx.computeOnClient(mc -> keyIndex(core, key));
        ctx.runOnClient(mc -> {
            core.onFeatureKey(i, true);
            core.onFeatureKey(i, false);
        });
        ctx.waitForScreen(ModernScreenHost.class);
        ctx.waitTicks(2);
    }

    /** A left click at a GUI pixel through the game's mouse input. */
    private static void clickGui(ClientGameTestContext ctx, int gx, int gy) {
        double[] s = ctx.computeOnClient(mc -> new double[] {
            mc.getWindow().getScreenWidth() / (double) mc.getWindow().getGuiScaledWidth(),
            mc.getWindow().getScreenHeight() / (double) mc.getWindow().getGuiScaledHeight()});
        ctx.getInput().setCursorPos((gx + 0.5) * s[0], (gy + 0.5) * s[1]);
        ctx.waitTick();
        ctx.getInput().pressMouse(LEFT);
        ctx.waitTicks(2);
    }

    private static void clearPoints(ClientGameTestContext ctx, HengstCore core) {
        ctx.runOnClient(mc -> {
            while (!core.waypoints().points().isEmpty()) {
                core.waypoints().remove(0);
            }
        });
    }

    private static List<String> names(HengstCore core) {
        List<String> out = new ArrayList<>();
        for (Waypoint w : core.waypoints().points()) {
            out.add(w.name());
        }
        return out;
    }

    private static Recorder record(ClientGameTestContext ctx, HengstCore core) {
        return ctx.computeOnClient(mc -> {
            Recorder r = new Recorder(mc);
            core.onHudRender(r, 0.0F);
            return r;
        });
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
    static byte[] hugePng(int w, int h) {
        try {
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
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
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

    private static void writeFile(Path p, byte[] bytes) {
        try {
            Files.write(p, bytes);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    private static byte[] readBytes(Path p) {
        try {
            return Files.readAllBytes(p);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    /** The file's text, or "" while it does not exist (or is being replaced). */
    private static String readText(Path p) {
        try {
            return Files.isRegularFile(p) ? new String(Files.readAllBytes(p), StandardCharsets.UTF_8) : "";
        } catch (IOException e) {
            return "";
        }
    }

    private static void setModified(Path p, long millis) {
        try {
            Files.setLastModifiedTime(p, FileTime.fromMillis(millis));
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    private static long fileSize(Path p) {
        try {
            return Files.size(p);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    private static boolean sameDir(Path a, Path b) {
        try {
            return Files.isSameFile(a, b);
        } catch (IOException e) {
            return a.toAbsolutePath().normalize().equals(b.toAbsolutePath().normalize());
        }
    }

    private static void deleteQuietly(Path p) {
        try {
            Files.deleteIfExists(p);
        } catch (IOException e) {
            LOGGER.warn("[hengst-gametest] could not delete {}: {}", p, e.toString());
        }
    }

    // ---- shared with the big test class ----

    private static void setEnabled(ClientGameTestContext ctx, HengstCore core, String id, boolean on) {
        HengstClientGameTest.setEnabled(ctx, core, id, on);
    }

    private static void setOption(ClientGameTestContext ctx, HengstCore core, String id, String key, Object value) {
        HengstClientGameTest.setOption(ctx, core, id, key, value);
    }

    private static void command(TestSingleplayerContext world, String command) {
        HengstClientGameTest.command(world, command);
    }

    private static void face(ClientGameTestContext ctx, float yaw) {
        HengstClientGameTest.face(ctx, yaw);
    }

    private static BufferedImage shot(ClientGameTestContext ctx, String name) {
        return HengstClientGameTest.shot(ctx, name);
    }

    private static void clearToasts(ClientGameTestContext ctx) {
        HengstClientGameTest.clearToasts(ctx);
    }

    private static KeyMapping bindKey(ClientGameTestContext ctx, String name, int code) {
        return HengstClientGameTest.bindKey(ctx, name, code);
    }

    private static void unbindKey(ClientGameTestContext ctx, KeyMapping m) {
        HengstClientGameTest.unbindKey(ctx, m);
    }

    private static void waitUntil(ClientGameTestContext ctx, java.util.function.Predicate<Minecraft> condition,
            long maxMillis, String what) {
        HengstClientGameTest.waitUntil(ctx, condition, maxMillis, what);
    }

    private static Object field(Object owner, String name) {
        return HengstClientGameTest.field(owner, name);
    }

    private static int keyIndex(HengstCore core, String id) {
        for (int i = 0; i < core.keySpecs().size(); i++) {
            if (core.keySpecs().get(i).id().equals(id)) {
                return i;
            }
        }
        throw new AssertionError("no key " + id);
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
        private final Font font;
        final List<int[]> markers = new ArrayList<>();
        final List<String> labels = new ArrayList<>();
        int[] image;
        private int depth;
        private float ox;
        private float oy;
        private float scale = 1.0F;

        Recorder(Minecraft mc) {
            w = mc.getWindow().getGuiScaledWidth();
            h = mc.getWindow().getGuiScaledHeight();
            font = mc.font;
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
            return font.lineHeight;
        }

        @Override
        public int textWidth(String text) {
            return font.width(text);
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
