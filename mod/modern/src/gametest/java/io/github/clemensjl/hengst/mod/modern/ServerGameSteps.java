package io.github.clemensjl.hengst.mod.modern;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.chat.AutoGgTriggers;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.hud.TextHudModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.CooldownsModule;
import com.mojang.blaze3d.platform.InputConstants;
import java.awt.image.BufferedImage;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.io.UncheckedIOException;
import java.lang.reflect.Method;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Predicate;
import javax.imageio.ImageIO;
import net.fabricmc.fabric.api.client.gametest.v1.context.ClientGameTestContext;
import net.minecraft.client.CameraType;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.ChatComponent;
import net.minecraft.client.gui.components.PlayerTabOverlay;
import net.minecraft.client.gui.screens.ConnectScreen;
import net.minecraft.client.gui.screens.TitleScreen;
import net.minecraft.client.multiplayer.PlayerInfo;
import net.minecraft.client.multiplayer.ServerData;
import net.minecraft.client.multiplayer.resolver.ServerAddress;
import net.minecraft.network.chat.Component;
import net.minecraft.world.InteractionHand;
import net.minecraft.world.entity.animal.pig.Pig;
import org.slf4j.Logger;
import org.slf4j.LoggerFactory;

/**
 * The checks that need a server: a local vanilla test server on 127.0.0.1 (two of them, the second one reachable as
 * {@code localhost} and accepting transfers), started by hand before this phase and driven over RCON on 127.0.0.1.
 * Runs only with {@code -Dhengst.gametest.phase=server}; the addresses come from the {@code hengst.testserver.*}
 * properties. Nothing here connects anywhere else. The AutoGG trigger list is a test list for the two local hosts,
 * set through the feature's public setter (the shipped list names only hypixel.net); the own server locks are set
 * through the same lock view the settings screen uses.
 */
final class ServerGameSteps {
    private static final Logger LOGGER = LoggerFactory.getLogger("hengst-gametest");
    private static final String TRIGGER = "1st Killer - ";

    private final ClientGameTestContext ctx;
    private final HengstCore core;
    private final String addressA;
    private final String addressB;
    private final int rconA;
    private final int rconB;
    private final String rconPassword;
    private String name;

    private ServerGameSteps(ClientGameTestContext ctx, HengstCore core) {
        this.ctx = ctx;
        this.core = core;
        addressA = required("hengst.testserver.a");
        addressB = required("hengst.testserver.b");
        rconA = Integer.parseInt(required("hengst.testserver.rcon.a"));
        rconB = Integer.parseInt(required("hengst.testserver.rcon.b"));
        rconPassword = required("hengst.testserver.rcon.password");
        check(addressA.startsWith("127.0.0.1:") && addressB.startsWith("localhost:"), "local test servers only");
    }

    static void run(ClientGameTestContext ctx, HengstCore core) {
        new ServerGameSteps(ctx, core).run();
    }

    private void run() {
        try {
            ownLocks();
            serverA();
            transferToLockedHost();
            autoGg();
            combatOnServer();
            mapOnServers();
        } finally {
            ctx.runOnClient(mc -> {
                for (String id : new String[] {"freelook", "toggle_sprint", "zoom", "auto_text", "nick_hider",
                        "tab_ping", "server_address", "combo", "cooldowns", "waypoints", "minimap", "screenshots"}) {
                    core.activeProfile().module(id).setEnabled(false);
                }
                core.applyConfigForTest();
                mc.options.setCameraType(CameraType.FIRST_PERSON);
            });
            disconnect();
        }
    }

    // ---- M4: own lock set, kept over leaving and rejoining, ends on leaving ----

    private void ownLocks() {
        connect(addressB);
        name = ctx.computeOnClient(mc -> mc.getUser().getName());
        LOGGER.info("[hengst-gametest] INFO test player {}", name);
        setEnabled("server_address", true);
        waitText("server_address", t -> t.contains("localhost"), 3_000, "server address in the HUD");
        setEnabled("freelook", true);
        setEnabled("toggle_sprint", true);
        setEnabled("auto_text", true);
        check(on(24) && on(41), "freelook and toggle sprint run before the own lock");
        setOwnLock("freelook", true);
        setOwnLock("toggle_sprint", true);
        waitUntil(mc -> !FeatureState.on(24) && !FeatureState.on(41), 2_000, "own lock switches both off");
        check(on(46), "auto text not locked here");
        Path settings = ctx.computeOnClient(mc -> mc.gameDirectory.toPath().resolve("config/hengst/settings.json"));
        waitUntil(mc -> fileHas(settings, "serverLocks") && fileHas(settings, "localhost"), 6_000,
                "the own lock is saved under serverLocks with the host");
        pass("M4 own lock on the host switches the features off and is saved");

        disconnect();
        waitUntil(mc -> FeatureState.on(24) && FeatureState.on(41), 2_000, "the lock ends on leaving");
        pass("M4 own lock ends on leaving the server");

        connect(addressB);
        waitUntil(mc -> !FeatureState.on(24) && !FeatureState.on(41), 2_000, "the own lock is set again on rejoining");
        pass("M4 own lock still set after leaving and rejoining");
        disconnect();
    }

    // ---- server A (127.0.0.1, unlisted): address, tab ping, nick with team prefix ----

    private void serverA() {
        connect(addressA);
        check(on(24) && on(41), "no lock on 127.0.0.1");
        waitText("server_address", t -> t.contains("127.0.0.1"), 3_000, "server address in the HUD");
        pass("M1b server address in the HUD: " + text("server_address"));

        // 19: the number in the player list (shown on a server even alone). The server measures the latency with its
        // keep-alive (every 15 s); before that it is 0 and the tweak shows "?". Over loopback it may stay 0.
        for (int i = 0; i < 25 * 20 && ctx.computeOnClient(mc -> ownInfo(mc).getLatency()) <= 0; i += 20) {
            ctx.waitTicks(20);
        }
        int latency = ctx.computeOnClient(mc -> ownInfo(mc).getLatency());
        int colour = ctx.computeOnClient(mc -> core.tabPingTweak().colour(latency)) & 0xFFFFFF;
        String number = ctx.computeOnClient(mc -> core.tabPingTweak().text(latency));
        setEnabled("tab_ping", true);
        int with = tabPixels(colour, "hengst-srv-tabping-on");
        setEnabled("tab_ping", false);
        int without = tabPixels(colour, "hengst-srv-tabping-off");
        check(with > 4 && with > 2 * without, "ping number '" + number + "' in colour " + Integer.toHexString(colour)
                + ": " + with + " pixels, " + without + " without the tweak");
        pass("M2 tab ping: number '" + number + "' (latency " + latency + ") drawn in the player list");

        // 47: own tab entry with a team prefix from the server.
        rcon(rconA, "team add hengst");
        rcon(rconA, "team modify hengst prefix \"[T] \"");
        rcon(rconA, "team join hengst " + name);
        waitUntil(mc -> ("[T] " + name).equals(tabName(mc)), 3_000, "the team prefix in the tab list");
        setOption("nick_hider", "nick", "Ghost");
        setEnabled("nick_hider", true);
        waitUntil(mc -> "[T] Ghost".equals(tabName(mc)), 2_000, "nick with the team prefix in the tab list");
        setEnabled("nick_hider", false);
        rcon(rconA, "team remove hengst");
        pass("M6 nick in the tab list keeps the team prefix: [T] Ghost");
    }

    // ---- M4 hardening: /transfer from the unlisted host to the locked one; held keys let go ----

    private void transferToLockedHost() {
        // The hold keys are held through the game's input (the adapter reads them each tick), the sprint toggle is a
        // press and goes through the core as the key handler would send it.
        net.minecraft.client.KeyMapping freelook =
                HengstClientGameTest.bindKey(ctx, "key.hengst.freelook.hold", InputConstants.KEY_U);
        net.minecraft.client.KeyMapping zoom =
                HengstClientGameTest.bindKey(ctx, "key.hengst.zoom.hold", InputConstants.KEY_J);
        int sprint = featureKey("toggle_sprint.sprint");
        setEnabled("zoom", true);
        float base = ctx.computeOnClient(mc -> (float) mc.options.fov().get().intValue());
        ctx.getInput().holdKey(freelook);
        ctx.getInput().holdKey(zoom);
        ctx.runOnClient(mc -> {
            core.onFeatureKey(sprint, true);
            core.onFeatureKey(sprint, false);
        });
        ctx.waitTicks(5);
        check(ctx.computeOnClient(mc -> mc.options.getCameraType()) == CameraType.THIRD_PERSON_BACK,
                "freelook held before the transfer");
        check(ctx.computeOnClient(mc -> mc.options.keySprint.isDown()), "toggled sprint held before the transfer");
        float zoomed = ctx.computeOnClient(mc -> ModernCamera.lastWorldFov());
        check(zoomed < base - 1f, "zoom held before the transfer: " + zoomed);

        rcon(rconA, "transfer localhost " + port(addressB) + " " + name);
        waitUntil(mc -> !FeatureState.on(24) && !FeatureState.on(41) && mc.player != null && mc.level != null,
                20_000, "after the transfer to the locked host both are locked (own lock of the target host)");
        ctx.waitTicks(5);
        check(ctx.computeOnClient(mc -> mc.options.getCameraType()) == CameraType.FIRST_PERSON,
                "freelook let go on the locked host");
        check(!ctx.computeOnClient(mc -> mc.options.keySprint.isDown()), "toggled sprint let go on the locked host");
        float after = ctx.computeOnClient(mc -> ModernCamera.lastWorldFov());
        LOGGER.info("[hengst-gametest] INFO zoom after the transfer (zoom is not lockable, key still held): FOV {} for {}",
                after, base);
        ctx.getInput().releaseKey(freelook);
        ctx.getInput().releaseKey(zoom);
        ctx.waitTicks(2);
        HengstClientGameTest.unbindKey(ctx, freelook);
        HengstClientGameTest.unbindKey(ctx, zoom);
        setEnabled("zoom", false);
        pass("M4 transfer from 127.0.0.1 to the locked host localhost: locks apply, freelook and sprint let go");
    }

    // ---- M6 AutoGG on server B (now connected through the transfer) ----

    private void autoGg() {
        String host = "localhost";
        AutoGgTriggers triggers = AutoGgTriggers.parse("{\"schema\":1,\"servers\":[{\"hosts\":[\"localhost\","
                + "\"127.0.0.1\"],\"triggers\":[\"" + TRIGGER + "\"]}]}", w -> LOGGER.warn("[hengst-gametest] {}", w));
        check(triggers.matches(host, TRIGGER + "Steve"), "the test list matches the host");
        ctx.runOnClient(mc -> core.autoText().setTriggers(triggers));
        setOption("auto_text", "autogg", true);
        setOption("auto_text", "autogg_text", "gg");
        setEnabled("auto_text", true);
        ctx.runOnClient(mc -> chat(mc).clearMessages(false));
        String gg = "<" + name + "> gg";

        long first = System.nanoTime();
        rcon(rconB, "tellraw @a \"" + TRIGGER + "Steve\"");
        waitUntil(mc -> count(mc, gg) == 1, 4_000, "AutoGG sends once on a trigger line from the server");
        rcon(rconB, "tellraw @a \"" + TRIGGER + "Alex\"");
        waitRealTime(4_000);
        check(ctx.computeOnClient(mc -> count(mc, gg)) == 1, "a second trigger within 10 s sends nothing");
        pass("M6 AutoGG: one gg on a trigger line, nothing on a second one within 10 s");

        waitRealTime(11_000 - (System.nanoTime() - first) / 1_000_000L);
        ctx.runOnClient(mc -> mc.getConnection().sendChat(TRIGGER + "Bob"));
        waitUntil(mc -> count(mc, "<" + name + "> " + TRIGGER + "Bob") == 1, 3_000, "the player line arrives");
        waitRealTime(3_500);
        check(ctx.computeOnClient(mc -> count(mc, gg)) == 1, "a player line with the trigger sends nothing");
        rcon(rconB, "title @a actionbar \"" + TRIGGER + "Zed\"");
        waitRealTime(3_500);
        check(ctx.computeOnClient(mc -> count(mc, gg)) == 1, "the action bar with the trigger sends nothing");
        rcon(rconB, "tellraw @a \"" + TRIGGER + "Kim\"");
        waitUntil(mc -> count(mc, gg) == 2, 4_000, "control: a server line after 10 s sends again");
        pass("M6 AutoGG: player line and action bar send nothing, a server line after 10 s sends again");

        int key = featureKey("auto_text.1");
        setOption("auto_text", "text_1", "hengst key text");
        waitRealTime(3_500);
        press(key);
        waitUntil(mc -> count(mc, "<" + name + "> hengst key text") == 1, 4_000, "the text key sends its text");
        setOption("auto_text", "text_1", "/say hengst-cmd");
        waitRealTime(3_500);
        press(key);
        waitRealTime(3_000);
        check(ctx.computeOnClient(mc -> contains(mc, "hengst-cmd")) == 0, "a text starting with '/' is never sent");
        pass("M6 text key sends its text once; a command text is not sent");

        long last = System.nanoTime();
        setOwnLock("auto_text", true);
        waitUntil(mc -> !FeatureState.on(46), 2_000, "auto text locked on this host");
        waitRealTime(11_000 - (System.nanoTime() - last) / 1_000_000L);
        setOption("auto_text", "text_1", "hengst locked text");
        rcon(rconB, "tellraw @a \"" + TRIGGER + "Max\"");
        press(key);
        waitRealTime(4_000);
        check(ctx.computeOnClient(mc -> count(mc, gg)) == 2, "locked: AutoGG sends nothing");
        check(ctx.computeOnClient(mc -> contains(mc, "hengst locked text")) == 0, "locked: the text key sends nothing");
        setOwnLock("auto_text", false);
        setEnabled("auto_text", false);
        pass("M6 with auto_text locked on the host nothing is sent");
    }

    // ---- M3 against the server: combo and the pearl cooldown ----

    private void combatOnServer() {
        rcon(rconB, "kill @e[type=minecraft:pig]");
        rcon(rconB, "execute at " + name + " run summon minecraft:pig ~ ~ ~3 {NoAI:1b,Invulnerable:1b,Silent:1b}");
        waitUntil(mc -> pig(mc) != null, 5_000, "the test pig on the client");
        setEnabled("combo", true);
        ctx.runOnClient(mc -> mc.gameMode.attack(mc.player, pig(mc)));
        ctx.waitTicks(12);
        ctx.runOnClient(mc -> mc.gameMode.attack(mc.player, pig(mc)));
        waitText("combo", "Combo: 2"::equals, 1_000, "two hits on the server count 2");
        waitText("combo", String::isEmpty, 4_000, "the combo ends three seconds after the last hit");
        ctx.runOnClient(mc -> mc.gameMode.attack(mc.player, pig(mc)));
        waitText("combo", "Combo: 1"::equals, 1_000, "a new hit starts at 1");
        rcon(rconB, "damage " + name + " 1 minecraft:generic");
        waitText("combo", String::isEmpty, 2_000, "damage from the server ends the combo");
        setEnabled("combo", false);
        rcon(rconB, "kill @e[type=minecraft:pig]");
        rcon(rconB, "effect give " + name + " minecraft:instant_health 1 5");
        pass("M3 combo against the server: 2 hits, ends after 3 s and on damage");

        rcon(rconB, "item replace entity " + name + " weapon.mainhand with minecraft:ender_pearl 4");
        waitUntil(mc -> mc.player.getMainHandItem().getCount() == 4, 3_000, "pearls in the hand");
        setEnabled("cooldowns", true);
        CooldownsModule cooldowns = (CooldownsModule) core.registry().byId("cooldowns");
        ctx.runOnClient(mc -> mc.gameMode.useItem(mc.player, InteractionHand.MAIN_HAND));
        waitUntil(mc -> cooldowns.entryCount() == 1, 2_000, "the pearl cooldown is shown");
        waitUntil(mc -> cooldowns.entryCount() == 0, 4_000, "the entry goes when the cooldown ends");
        setEnabled("cooldowns", false);
        rcon(rconB, "clear " + name);
        pass("M3 cooldowns against the server: a thrown pearl shows and ends");
    }

    // ---- M8: one waypoint list per server, own lock of 44 and 45, saving while the gallery decodes ----

    private void mapOnServers() {
        Path fileA = waypointFile(addressA);
        Path fileB = waypointFile(addressB);
        check(!fileA.equals(fileB), "two hosts, two file names");

        connect(addressA);
        setEnabled("waypoints", true);
        setEnabled("minimap", true);
        setEnabled("screenshots", true);
        waitUntil(mc -> FeatureState.on(44) && FeatureState.on(45), 2_000, "waypoints and minimap on");
        ctx.waitTicks(20); // the list loads on the file thread; a key does nothing while it loads
        check(points() == 0, "A starts with an empty list");
        addWaypoint();
        waitUntil(mc -> core.waypoints().points().size() == 1, 2_000, "one point on A");
        disconnect();
        waitUntil(mc -> Files.isRegularFile(fileA), 5_000, "A's list is saved on leaving: " + fileA.getFileName());

        connect(addressB);
        ctx.waitTicks(20);
        check(points() == 0, "B starts with its own empty list, nothing from A");
        addWaypoint();
        addWaypoint();
        waitUntil(mc -> core.waypoints().points().size() == 2, 2_000, "two points on B");
        disconnect();
        waitUntil(mc -> Files.isRegularFile(fileB), 5_000, "B's list is saved on leaving: " + fileB.getFileName());
        check(fileText(fileA).split("\"name\"", -1).length - 1 == 1, "A's file still holds one point");
        check(fileText(fileB).split("\"name\"", -1).length - 1 == 2, "B's file holds two points");

        connect(addressA);
        waitUntil(mc -> core.waypoints().points().size() == 1, 5_000, "A loads its own list again (1 point)");
        pass("M8 one waypoint list per server: 127.0.0.1 1 point (" + fileA.getFileName() + "), localhost 2 points ("
                + fileB.getFileName() + "), no crosstalk");

        // Own lock of 44 and 45 on A: markers and map gone at once, file stays, back after unlocking.
        ctx.waitTicks(2 * 16 + 10);
        HengstClientGameTest.clearToasts(ctx);
        BufferedImage withMap = shot("hengst-srv-m8-map-on");
        waitUntil(mc -> minimapField("image") != null, 2_000, "the minimap has its texture");
        byte[] before = fileBytes(fileA);
        setOwnLock("waypoints", true);
        setOwnLock("minimap", true);
        check(!on(44) && !on(45), "the own lock switches waypoints and minimap off in the same pass");
        check(points() == 0, "the markers' list left memory with the lock");
        check(minimapField("image") == null, "the minimap texture is released with the lock");
        BufferedImage locked = shot("hengst-srv-m8-map-locked");
        int gone = differingTopRight(withMap, locked);
        check(gone > 500, "the map is gone from the screen: " + gone + " pixels top right changed");
        ctx.waitTicks(40);
        check(minimapInt("scan") == 0 && minimapField("image") == null,
                "while locked the minimap reads nothing (scan " + minimapInt("scan") + ")");
        check(Files.isRegularFile(fileA) && java.util.Arrays.equals(before, fileBytes(fileA)),
                "the waypoint file stays unchanged while locked");
        setOwnLock("waypoints", false);
        setOwnLock("minimap", false);
        waitUntil(mc -> FeatureState.on(44) && FeatureState.on(45), 2_000, "unlocked again");
        waitUntil(mc -> core.waypoints().points().size() == 1, 5_000, "the point is back after unlocking");
        ctx.waitTicks(2 * 16 + 10);
        waitUntil(mc -> minimapField("image") != null, 2_000, "the minimap has a texture again");
        BufferedImage back = shot("hengst-srv-m8-map-back");
        int shown = differingTopRight(locked, back);
        check(shown > 500, "the map is back on the screen: " + shown + " pixels top right changed");
        pass("M8 own lock of waypoints and minimap: both off at once, map gone (" + gone + " px), file kept, nothing "
                + "read while locked, both back after unlocking (" + shown + " px)");

        // A point set right before paging through the gallery (decode work on the file thread) is in the file
        // after leaving.
        for (int i = 0; i < 12; i++) {
            ctx.takeScreenshot("hengst-srv-m8-gallery-" + i);
        }
        addWaypoint();
        waitUntil(mc -> core.waypoints().points().size() == 2, 2_000, "a second point on A");
        int open = featureKey("screenshots.open");
        ctx.runOnClient(mc -> {
            core.onFeatureKey(open, true);
            core.onFeatureKey(open, false);
        });
        ctx.waitForScreen(ModernScreenHost.class);
        for (int i = 0; i < 6; i++) {
            ctx.getInput().pressKey(InputConstants.KEY_RIGHT);
            ctx.waitTick();
        }
        ctx.setScreen(() -> null);
        ctx.waitForScreen(null);
        disconnect();
        waitUntil(mc -> fileText(fileA).split("\"name\"", -1).length - 1 == 2, 5_000,
                "the point set before paging is in the file after leaving");
        pass("M8 a point set right before paging through the gallery is saved on leaving");
    }

    private void addWaypoint() {
        int add = featureKey("waypoints.add");
        ctx.runOnClient(mc -> {
            core.onFeatureKey(add, true);
            core.onFeatureKey(add, false);
        });
        ctx.waitTick();
    }

    private int points() {
        return ctx.computeOnClient(mc -> core.waypoints().points().size());
    }

    private Path waypointFile(String address) {
        String host = io.github.clemensjl.hengst.mod.common.restrict.HostNames.normalize(address);
        return ctx.computeOnClient(mc -> mc.gameDirectory.toPath().resolve("config/hengst/waypoints")
                .resolve(io.github.clemensjl.hengst.mod.common.files.SafeFiles.hashedName("waypoints",
                        "server\u0000" + host)));
    }

    private static String fileText(Path file) {
        return new String(fileBytes(file), StandardCharsets.UTF_8);
    }

    private static byte[] fileBytes(Path file) {
        try {
            return Files.isRegularFile(file) ? Files.readAllBytes(file) : new byte[0];
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    private Object minimapField(String field) {
        return ctx.computeOnClient(mc -> {
            try {
                java.lang.reflect.Field f = core.registry().byId("minimap").getClass().getDeclaredField(field);
                f.setAccessible(true);
                return f.get(core.registry().byId("minimap"));
            } catch (ReflectiveOperationException e) {
                throw new AssertionError(e);
            }
        });
    }

    private int minimapInt(String field) {
        return (Integer) minimapField(field);
    }

    /** Pixels that differ in the top right fifth of the screen (the minimap's default place). */
    private static int differingTopRight(BufferedImage a, BufferedImage b) {
        int n = 0;
        int w = Math.min(a.getWidth(), b.getWidth());
        int h = Math.min(a.getHeight(), b.getHeight());
        for (int y = 0; y < h / 3; y++) {
            for (int x = w * 3 / 4; x < w; x++) {
                if ((a.getRGB(x, y) & 0xFFFFFF) != (b.getRGB(x, y) & 0xFFFFFF)) {
                    n++;
                }
            }
        }
        return n;
    }

    // ---- helpers ----

    private void connect(String address) {
        ctx.runOnClient(mc -> ConnectScreen.startConnecting(new TitleScreen(), mc, ServerAddress.parseString(address),
                new ServerData("hengst test", address, ServerData.Type.OTHER), false, null));
        waitUntil(mc -> mc.player != null && mc.level != null && mc.getConnection() != null
                && ModernPlatform.currentScreen(mc) == null,
                30_000, "joined " + address);
        ctx.waitTicks(20);
    }

    private void disconnect() {
        ctx.runOnClient(mc -> {
            if (mc.level != null) {
                mc.disconnect(new TitleScreen(), false);
            }
        });
        waitUntil(mc -> mc.level == null && mc.player == null, 10_000, "left the server");
        ctx.waitTicks(5);
    }

    private void setOwnLock(String id, boolean locked) {
        ctx.runOnClient(mc -> {
            try {
                Method m = HengstCore.class.getDeclaredMethod("lockView");
                m.setAccessible(true);
                Object view = m.invoke(core);
                Method set = view.getClass().getMethod("setOwnLocked", Feature.class, boolean.class);
                set.setAccessible(true);
                set.invoke(view, core.registry().byId(id), locked);
            } catch (ReflectiveOperationException e) {
                throw new AssertionError(e);
            }
            // The switch takes effect with the next configuration pass, as on closing the settings (LockView).
            core.applyConfigForTest();
        });
        ctx.waitTicks(2);
    }

    private int tabPixels(int colour, String shot) {
        // The "chat messages can't be verified" toast of an offline server covers the top of the player list.
        HengstClientGameTest.clearToasts(ctx);
        ctx.getInput().holdKey(o -> o.keyPlayerList);
        ctx.waitTicks(4);
        BufferedImage img = shot(shot);
        ctx.getInput().releaseKey(o -> o.keyPlayerList);
        int n = 0;
        for (int y = 0; y < img.getHeight() / 3; y++) {
            for (int x = 0; x < img.getWidth(); x++) {
                // The game draws the grey AAAAAA as A8A8A8: a few steps per channel are allowed.
                int p = img.getRGB(x, y);
                if (Math.abs(((p >> 16) & 0xFF) - ((colour >> 16) & 0xFF)) <= 4
                        && Math.abs(((p >> 8) & 0xFF) - ((colour >> 8) & 0xFF)) <= 4
                        && Math.abs((p & 0xFF) - (colour & 0xFF)) <= 4) {
                    n++;
                }
            }
        }
        return n;
    }

    private BufferedImage shot(String name) {
        Path path = ctx.takeScreenshot(name);
        LOGGER.info("[hengst-gametest] screenshot {}", path);
        try {
            BufferedImage img = ImageIO.read(path.toFile());
            check(img != null, "screenshot readable: " + path);
            return img;
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    private static PlayerInfo ownInfo(Minecraft mc) {
        return mc.getConnection().getPlayerInfo(mc.player.getUUID());
    }

    private static String tabName(Minecraft mc) {
        PlayerInfo info = ownInfo(mc);
        return info == null ? null : tabList(mc).getNameForDisplay(info).getString();
    }

    private static PlayerTabOverlay tabList(Minecraft mc) {
        //? if >=26.1 {
        return mc.gui.hud.getTabList();
        //?} else {
        /*return mc.gui.getTabList();
        *///?}
    }

    private static ChatComponent chat(Minecraft mc) {
        return ModernChat.chatOf(mc);
    }

    /** Stored chat lines whose plain text equals {@code line}. */
    private static int count(Minecraft mc, String line) {
        int n = 0;
        for (String s : lines(mc)) {
            if (s.equals(line)) {
                n++;
            }
        }
        return n;
    }

    private static int contains(Minecraft mc, String part) {
        int n = 0;
        for (String s : lines(mc)) {
            if (s.contains(part)) {
                n++;
            }
        }
        return n;
    }

    private static List<String> lines(Minecraft mc) {
        List<String> out = new ArrayList<>();
        try {
            java.lang.reflect.Field f = ChatComponent.class.getDeclaredField("allMessages");
            f.setAccessible(true);
            for (Object m : (List<?>) f.get(chat(mc))) {
                out.add(((Component) m.getClass().getMethod("content").invoke(m)).getString());
            }
        } catch (ReflectiveOperationException e) {
            throw new AssertionError(e);
        }
        return out;
    }

    private static Pig pig(Minecraft mc) {
        List<Pig> pigs = mc.level.getEntitiesOfClass(Pig.class, mc.player.getBoundingBox().inflate(8));
        return pigs.isEmpty() ? null : pigs.get(0);
    }

    private void press(int key) {
        ctx.runOnClient(mc -> {
            core.onFeatureKey(key, true);
            core.onFeatureKey(key, false);
        });
    }

    private int featureKey(String id) {
        for (int i = 0; i < core.keySpecs().size(); i++) {
            if (core.keySpecs().get(i).id().equals(id)) {
                return i;
            }
        }
        throw new AssertionError("no key " + id);
    }

    private boolean on(int number) {
        return ctx.computeOnClient(mc -> FeatureState.on(number));
    }

    private String text(String id) {
        return ctx.computeOnClient(mc -> ((TextHudModule) core.registry().byId(id)).text());
    }

    private void setEnabled(String id, boolean on) {
        ctx.runOnClient(mc -> {
            core.activeProfile().module(id).setEnabled(on);
            core.applyConfigForTest();
        });
        ctx.waitTick();
    }

    private void setOption(String id, String key, Object value) {
        ctx.runOnClient(mc -> {
            core.activeProfile().module(id).setOption(key, value);
            core.applyConfigForTest();
        });
    }

    private void waitText(String id, Predicate<String> ok, long maxMillis, String what) {
        long deadline = System.nanoTime() + maxMillis * 1_000_000L;
        ctx.waitFor(mc -> ok.test(((TextHudModule) core.registry().byId(id)).text()) || System.nanoTime() > deadline,
                ClientGameTestContext.NO_TIMEOUT);
        String t = text(id);
        check(ok.test(t), what + " within " + maxMillis + " ms: text '" + t + "'");
    }

    private void waitUntil(Predicate<Minecraft> condition, long maxMillis, String what) {
        long deadline = System.nanoTime() + maxMillis * 1_000_000L;
        ctx.waitFor(mc -> condition.test(mc) || System.nanoTime() > deadline, ClientGameTestContext.NO_TIMEOUT);
        check(ctx.computeOnClient(condition::test), what + " within " + maxMillis + " ms");
    }

    private void waitRealTime(long millis) {
        long deadline = System.nanoTime() + Math.max(0, millis) * 1_000_000L;
        ctx.waitFor(mc -> System.nanoTime() >= deadline, ClientGameTestContext.NO_TIMEOUT);
    }

    private static boolean fileHas(Path file, String part) {
        try {
            return Files.exists(file) && new String(Files.readAllBytes(file), StandardCharsets.UTF_8).contains(part);
        } catch (IOException e) {
            return false;
        }
    }

    private static int port(String address) {
        return Integer.parseInt(address.substring(address.lastIndexOf(':') + 1));
    }

    private static String required(String key) {
        String v = System.getProperty(key);
        check(v != null && !v.isEmpty(), "property " + key + " set");
        return v;
    }

    /** One RCON command to the local test server (127.0.0.1 only); returns the reply. */
    private String rcon(int port, String command) {
        try (Socket s = new Socket()) {
            s.connect(new InetSocketAddress("127.0.0.1", port), 3_000);
            s.setSoTimeout(5_000);
            OutputStream out = s.getOutputStream();
            DataInputStream in = new DataInputStream(s.getInputStream());
            send(out, 1, 3, rconPassword);
            check(readPacket(in) == 1, "RCON login");
            send(out, 2, 2, command);
            readPacket(in);
            String reply = new String(lastReply, StandardCharsets.UTF_8);
            LOGGER.info("[hengst-gametest] RCON {} -> {}", command, reply);
            return reply;
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }

    private byte[] lastReply = new byte[0];

    private static void send(OutputStream out, int id, int type, String body) throws IOException {
        byte[] b = body.getBytes(StandardCharsets.UTF_8);
        ByteBuffer buf = ByteBuffer.allocate(4 + 4 + 4 + b.length + 2).order(ByteOrder.LITTLE_ENDIAN);
        buf.putInt(4 + 4 + b.length + 2).putInt(id).putInt(type).put(b).put((byte) 0).put((byte) 0);
        out.write(buf.array());
        out.flush();
    }

    /** Reads one packet: returns its request id (-1 for a failed login) and keeps its body in lastReply. */
    private int readPacket(DataInputStream in) throws IOException {
        int len = Integer.reverseBytes(in.readInt());
        byte[] rest = new byte[len];
        in.readFully(rest);
        ByteBuffer buf = ByteBuffer.wrap(rest).order(ByteOrder.LITTLE_ENDIAN);
        int id = buf.getInt();
        buf.getInt();
        ByteArrayOutputStream body = new ByteArrayOutputStream();
        while (buf.remaining() > 2) {
            body.write(buf.get());
        }
        lastReply = body.toByteArray();
        return id;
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
