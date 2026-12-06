package io.github.clemensjl.hengst.mod.modern;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.files.SafeFiles;
import io.github.clemensjl.hengst.mod.common.platform.DynamicImage;
import io.github.clemensjl.hengst.mod.common.platform.MapView;
import io.github.clemensjl.hengst.mod.common.platform.Platform;
import java.nio.file.Files;
import java.nio.file.Path;
import net.fabricmc.fabric.api.client.gametest.v1.context.ClientGameTestContext;
import net.fabricmc.fabric.api.client.gametest.v1.context.TestSingleplayerContext;
import net.minecraft.client.gui.screens.Screen;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * M8 in a single-player world: screenshots (43), waypoints (44), minimap (45). Prepared, not yet run in the game. The
 * server lock and the second world are steps of the manual test (docs), not of this class.
 */
final class MapGameSteps {
    private static final Logger LOGGER = LoggerFactory.getLogger("hengst-gametest");

    private MapGameSteps() {}

    static void run(ClientGameTestContext ctx, TestSingleplayerContext world, HengstCore core) {
        Platform platform = core.context().platform();
        try {
            surface(ctx, platform);
            image(ctx, platform);
            waypoints(ctx, core, platform);
            minimap(ctx, core);
            gallery(ctx, core, platform);
        } finally {
            ctx.runOnClient(mc -> {
                for (String id : new String[] {"screenshots", "waypoints", "minimap"}) {
                    core.activeProfile().module(id).setEnabled(false);
                }
                core.applyConfigForTest();
            });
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
}
