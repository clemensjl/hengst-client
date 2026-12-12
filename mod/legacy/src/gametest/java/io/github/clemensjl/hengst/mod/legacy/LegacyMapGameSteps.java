package io.github.clemensjl.hengst.mod.legacy;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.files.SafeFiles;
import io.github.clemensjl.hengst.mod.common.platform.DynamicImage;
import io.github.clemensjl.hengst.mod.common.platform.MapView;
import io.github.clemensjl.hengst.mod.common.platform.Platform;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.concurrent.Callable;
import java.util.concurrent.TimeUnit;
import net.minecraft.client.MinecraftClient;
import org.apache.logging.log4j.LogManager;
import org.apache.logging.log4j.Logger;

/**
 * M8 in a 1.8.9 single-player world: screenshots (43), waypoints (44), minimap (45). Prepared, not yet run in the game.
 * The server lock and the second world are steps of the manual test (docs). Called from the game test thread.
 */
final class LegacyMapGameSteps {
    private static final Logger LOGGER = LogManager.getLogger("hengst-gametest");

    private LegacyMapGameSteps() {}

    static void run(final HengstCore core) throws Exception {
        final Platform platform = core.context().platform();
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
        } finally {
            onClient(() -> {
                for (String id : new String[] {"screenshots", "waypoints", "minimap"}) {
                    core.activeProfile().module(id).setEnabled(false);
                }
                core.applyConfigForTest();
                MinecraftClient.getInstance().setScreen(null);
                return null;
            });
        }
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
}
