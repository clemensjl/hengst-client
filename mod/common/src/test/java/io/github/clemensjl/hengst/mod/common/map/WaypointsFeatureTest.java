package io.github.clemensjl.hengst.mod.common.map;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGate;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.feature.RestrictionPolicy;
import io.github.clemensjl.hengst.mod.common.files.IoWorker;
import io.github.clemensjl.hengst.mod.common.files.SafeFiles;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.restrict.Lockable;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Clock;
import java.util.Collections;
import java.util.List;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** M8 44: own points per server and world, drawn as markers where the camera sees them, gone at once when locked. */
class WaypointsFeatureTest {
    @TempDir Path config;
    final Profile profile = new Profile();
    final WaypointsFeature wp = new WaypointsFeature();
    FakePlatform game;

    static void publish(WaypointsFeature f, Profile p, RestrictionPolicy policy) {
        f.onConfigChanged(p.module(f.id()));
        boolean was = FeatureState.on(f.number());
        FeatureState.rewrite(Collections.singletonList(f), p, new FeatureGate(GameVersion.V1_8_9, policy));
        if (was != FeatureState.on(f.number())) f.onGateChanged(FeatureState.on(f.number()));
    }

    @BeforeEach void setUp() {
        game = new FakePlatform(config);
        game.inWorld = true;
        game.worldIdentity = new Object();
        game.serverAddress = "mc.example.net";
        game.playerX = 0.5;
        game.playerY = 64;
        game.playerZ = 0.5;
        wp.setStore(new WaypointStore(config, IoWorker.direct(), Clock.systemUTC()));
        profile.module("waypoints").setEnabled(true);
        publish(wp, profile, RestrictionPolicy.NONE);
        wp.tick(game);
    }

    @AfterEach void tearDown() {
        profile.module("waypoints").setEnabled(false);
        publish(wp, profile, RestrictionPolicy.NONE);
    }

    void pressAdd() {
        wp.onKey(0, true, 0);
        wp.onKey(0, false, 0);
    }

    int markers(FakeCanvas c) {
        int n = 0;
        for (String s : c.calls) if (s.startsWith("fill")) n++;
        return n;
    }

    @Test void identity_keys_and_lock() {
        assertEquals(44, wp.number());
        assertEquals("waypoints", wp.id());
        List<KeySpec> keys = wp.keys();
        assertEquals("waypoints.add", keys.get(0).id());
        assertEquals("waypoints.list", keys.get(1).id());
        assertTrue(Lockable.is("waypoints"));
        for (GameVersion v : GameVersion.values()) assertTrue(wp.supports(v));
    }

    @Test void a_key_adds_a_point_where_the_player_stands() {
        game.playerX = -10.7;
        game.playerZ = 20.2;
        game.playerY = 70.9;
        wp.tick(game);
        pressAdd();
        assertEquals(1, wp.points().size());
        Waypoint p = wp.points().get(0);
        assertEquals(-11, p.x());
        assertEquals(70, p.y());
        assertEquals(20, p.z());
        assertEquals("minecraft:overworld", p.dimension());
        assertEquals("Waypoint 1", p.name());
    }

    @Test void points_are_saved_after_a_pause_and_belong_to_their_server() throws Exception {
        pressAdd();
        for (int i = 0; i < WaypointsFeature.SAVE_DELAY_TICKS; i++) wp.tick(game);
        Path file = config.resolve("hengst/waypoints").resolve(
                SafeFiles.hashedName("waypoints", "server\u0000mc.example.net"));
        assertTrue(Files.isRegularFile(file));
        game.serverAddress = "other.example.org";
        game.worldIdentity = new Object();
        wp.tick(game);
        assertTrue(wp.points().isEmpty(), "another server, another list");
        game.serverAddress = "MC.Example.NET:25565";
        game.worldIdentity = new Object();
        wp.tick(game);
        assertEquals(1, wp.points().size(), "the same server under another spelling");
    }

    // ---- M8 security review: a save the file thread refuses is not lost ----

    Path serverFile() {
        return config.resolve("hengst/waypoints").resolve(SafeFiles.hashedName("waypoints", "server\u0000mc.example.net"));
    }

    /** A file thread held by a blocker, its queue filled to the brim; {@code bulk} places hold decoding work. */
    static IoWorker fullWorker(java.util.concurrent.CountDownLatch release, boolean bulk) throws Exception {
        IoWorker io = new IoWorker();
        java.util.concurrent.CountDownLatch started = new java.util.concurrent.CountDownLatch(1);
        assertTrue(io.submit(() -> {
            started.countDown();
            try {
                release.await(10, java.util.concurrent.TimeUnit.SECONDS);
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        }));
        assertTrue(started.await(5, java.util.concurrent.TimeUnit.SECONDS));
        while (bulk && io.submitBulk(() -> { })) { }
        while (io.submit(() -> { })) { }
        return io;
    }

    static void drain(IoWorker io) throws Exception {
        java.util.concurrent.CountDownLatch done = new java.util.concurrent.CountDownLatch(1);
        long end = System.nanoTime() + 5_000_000_000L;
        while (!io.submit(done::countDown)) {
            assertTrue(System.nanoTime() < end, "the queue drains");
            Thread.sleep(5);
        }
        assertTrue(done.await(5, java.util.concurrent.TimeUnit.SECONDS));
    }

    @Test void a_refused_save_stays_pending_and_is_tried_again() throws Exception {
        java.util.concurrent.CountDownLatch release = new java.util.concurrent.CountDownLatch(1);
        IoWorker io = fullWorker(release, false);
        try {
            wp.setStore(new WaypointStore(config, io, Clock.systemUTC()));
            pressAdd();
            for (int i = 0; i < WaypointsFeature.SAVE_DELAY_TICKS; i++) wp.tick(game);
            release.countDown();
            drain(io);
            assertFalse(Files.exists(serverFile()), "the first try was refused");
            for (int i = 0; i < WaypointsFeature.SAVE_DELAY_TICKS; i++) wp.tick(game);
            drain(io);
            assertTrue(Files.isRegularFile(serverFile()), "tried again");
        } finally {
            release.countDown();
            io.shutdown(2000);
        }
    }

    @Test void leaving_the_world_with_a_full_queue_drops_decoding_and_saves() throws Exception {
        java.util.concurrent.CountDownLatch release = new java.util.concurrent.CountDownLatch(1);
        IoWorker io = fullWorker(release, true);
        try {
            wp.setStore(new WaypointStore(config, io, Clock.systemUTC()));
            pressAdd();
            game.inWorld = false;
            wp.tick(game);
            release.countDown();
            drain(io);
            assertTrue(Files.isRegularFile(serverFile()));
        } finally {
            release.countDown();
            io.shutdown(2000);
        }
    }

    @Test void stopping_with_a_full_queue_keeps_the_change() throws Exception {
        java.util.concurrent.CountDownLatch release = new java.util.concurrent.CountDownLatch(1);
        IoWorker io = fullWorker(release, true);
        wp.setStore(new WaypointStore(config, io, Clock.systemUTC()));
        pressAdd();
        wp.flush(); // what the core does when the client stops, before the worker shuts down
        release.countDown();
        io.shutdown(5000);
        assertTrue(Files.isRegularFile(serverFile()));
    }

    @Test void single_player_points_go_by_the_save_folder() {
        game.serverAddress = null;
        game.singleplayerWorld = "New World";
        game.worldIdentity = new Object();
        wp.tick(game);
        pressAdd();
        wp.flush();
        assertTrue(Files.isRegularFile(config.resolve("hengst/waypoints").resolve(
                SafeFiles.hashedName("waypoints", "world\u0000New World"))));
    }

    @Test void a_point_ahead_is_drawn_near_the_middle_and_a_point_behind_is_not() {
        pressAdd();
        game.playerZ = -19.5; // the point is 20 blocks ahead (yaw 0 looks to +z)
        wp.tick(game);
        FakeCanvas c = new FakeCanvas();
        wp.renderMarkers(c, game);
        assertEquals(1, markers(c), c.calls.toString());
        String fill = c.calls.get(0);
        String[] f = fill.split(" ");
        int x = Integer.parseInt(f[1]);
        int y = Integer.parseInt(f[2]);
        assertTrue(Math.abs(x + 2 - 160) <= 2, fill);
        assertTrue(y > 120 && y < 140, "a little below the eyes: " + fill);
        boolean label = false;
        for (String s : c.calls) if (s.startsWith("text Waypoint 1 (20 m)")) label = true;
        assertTrue(label, c.calls.toString());
        game.playerYaw = 180;
        c = new FakeCanvas();
        wp.renderMarkers(c, game);
        assertEquals(0, markers(c), "behind the camera");
    }

    @Test void markers_follow_the_dimension() {
        pressAdd();
        game.playerZ = -20.5;
        game.dimensionId = "minecraft:the_nether";
        game.worldIdentity = new Object();
        wp.tick(game);
        FakeCanvas c = new FakeCanvas();
        wp.renderMarkers(c, game);
        assertEquals(0, markers(c));
        assertEquals(1, wp.points().size(), "the list keeps points of every dimension");
    }

    @Test void a_lock_hides_everything_at_once_and_keeps_the_file() throws Exception {
        pressAdd();
        wp.flush();
        game.playerZ = -20.5;
        wp.tick(game);
        publish(wp, profile, (feature, server) -> true);
        FakeCanvas c = new FakeCanvas();
        wp.renderMarkers(c, game);
        assertTrue(c.calls.isEmpty());
        assertTrue(wp.points().isEmpty(), "nothing in memory while locked");
        pressAdd();
        assertTrue(wp.points().isEmpty(), "the key does nothing");
        publish(wp, profile, RestrictionPolicy.NONE);
        wp.tick(game);
        assertEquals(1, wp.points().size(), "back after the lock, from the file");
    }

    @Test void third_person_hides_markers_where_the_camera_is_unknown() {
        pressAdd();
        game.playerZ = -20.5;
        wp.tick(game);
        game.cameraDetached = true;
        FakeCanvas c = new FakeCanvas();
        wp.renderMarkers(c, game);
        assertTrue(c.calls.isEmpty());
    }

    @Test void the_list_renames_hides_and_removes() {
        pressAdd();
        pressAdd();
        wp.rename(0, "§cHome‮");
        assertEquals("Home", wp.points().get(0).name(), "a name is cleaned like foreign text");
        wp.setVisible(1, false);
        assertFalse(wp.points().get(1).visible());
        wp.remove(0);
        assertEquals(1, wp.points().size());
        assertEquals("Waypoint 2", wp.points().get(0).name());
    }

    @Test void the_number_of_points_is_bounded() {
        for (int i = 0; i < WaypointCodec.MAX_POINTS + 5; i++) pressAdd();
        assertEquals(WaypointCodec.MAX_POINTS, wp.points().size());
    }
}
