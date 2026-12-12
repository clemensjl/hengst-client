package io.github.clemensjl.hengst.mod.common.map;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGate;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.RestrictionPolicy;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.MapView;
import io.github.clemensjl.hengst.mod.common.platform.TimeSource;
import io.github.clemensjl.hengst.mod.common.restrict.Lockable;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakeImage;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.TestContexts;
import java.nio.file.Path;
import java.util.Collections;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/**
 * M8 45: the top surface of loaded columns only (no entities, no caves), scanned in the tick with a fixed budget,
 * uploaded at most once per tick, gone at once when locked.
 */
class MinimapModuleTest {
    @TempDir Path dir;
    final Profile profile = new Profile();
    final MinimapModule map = new MinimapModule();
    FakePlatform game;
    HudContext ctx;
    ModuleConfig cfg;
    int calls;

    /** Grass at y 64 everywhere loaded; a hill at x >= 5; chunks with x < -32 not loaded. */
    final MapView world = (x, z) -> {
        calls++;
        if (x < -32) return MapView.UNLOADED;
        return MapView.pack(x >= 5 ? 70 : 64, 0x7FB238);
    };

    void publish(RestrictionPolicy policy) {
        map.onConfigChanged(cfg);
        boolean was = FeatureState.on(45);
        FeatureState.rewrite(Collections.singletonList(map), profile, new FeatureGate(GameVersion.V1_8_9, policy));
        if (was != FeatureState.on(45)) map.onGateChanged(FeatureState.on(45));
    }

    @BeforeEach void setUp() {
        game = new FakePlatform(dir);
        game.inWorld = true;
        game.worldIdentity = new Object();
        game.map = world;
        ctx = TestContexts.context(game, TimeSource.SYSTEM, null, null);
        cfg = profile.module("minimap");
        cfg.setEnabled(true);
        publish(RestrictionPolicy.NONE);
    }

    @AfterEach void tearDown() {
        cfg.setEnabled(false);
        publish(RestrictionPolicy.NONE);
    }

    FakeImage image() {
        assertEquals(1, game.images.size());
        return game.images.get(0);
    }

    void fullScan() {
        for (int i = 0; i < MinimapModule.TICKS_PER_SCAN; i++) map.tick(ctx, cfg);
    }

    int pixel(int dx, int dz) {
        int half = MinimapModule.SIZE / 2;
        return image().pixels[(dz + half) * MinimapModule.SIZE + dx + half];
    }

    @Test void identity_place_and_lock() {
        assertEquals(45, map.number());
        assertEquals("minimap", map.id());
        assertEquals(Anchor.TOP_RIGHT, map.defaultAnchor());
        assertTrue(Lockable.is("minimap"));
        assertEquals(96, map.width(new FakeCanvas(), cfg));
    }

    @Test void each_tick_reads_at_most_the_budget_and_uploads_at_most_once() {
        map.tick(ctx, cfg);
        assertTrue(calls <= MinimapModule.BUDGET, calls + " columns in one tick");
        assertTrue(image().uploads <= 1);
        calls = 0;
        fullScan();
        assertTrue(calls <= MinimapModule.BUDGET * MinimapModule.TICKS_PER_SCAN);
        assertTrue(image().uploads <= MinimapModule.TICKS_PER_SCAN + 1);
    }

    @Test void colours_come_from_the_surface_with_height_shading_and_unloaded_columns_stay_dark() {
        fullScan();
        int flat = pixel(0, 0);
        assertEquals(0xFF000000, flat & 0xFF000000);
        assertNotEquals(0, flat & 0xFFFFFF);
        assertEquals(flat, pixel(-3, 7), "same height, same shade");
        assertEquals(MinimapModule.UNLOADED_COLOR, pixel(-40, 0), "a column the client has not loaded");
        int edgeOfHill = pixel(5, 0);
        assertEquals(flat, edgeOfHill, "shading compares with the north neighbour, which is as high");
    }

    @Test void moving_shifts_the_picture_instead_of_rescanning_everything() {
        fullScan();
        int before = pixel(4, 0); // flat, just west of the hill
        game.playerX = 1; // one block east
        calls = 0;
        map.tick(ctx, cfg);
        assertEquals(before, pixel(3, 0), "the old column moved one pixel west");
        assertTrue(calls <= MinimapModule.BUDGET);
    }

    @Test void render_draws_the_image_and_the_player_but_no_entities() {
        fullScan();
        FakeCanvas c = new FakeCanvas();
        map.render(c, cfg, ctx);
        assertTrue(c.calls.get(0).startsWith("image image128x128 0 0 96 96"), c.calls.toString());
        for (String s : c.calls) assertFalse(s.startsWith("item") || s.startsWith("icon"), s);
    }

    @Test void a_lock_removes_the_picture_at_once() {
        fullScan();
        publish((feature, server) -> true);
        assertTrue(image().closed, "the texture is released");
        FakeCanvas c = new FakeCanvas();
        map.render(c, cfg, ctx);
        assertTrue(c.calls.isEmpty());
        calls = 0;
        map.tick(ctx, cfg);
        assertEquals(0, calls, "nothing is read while locked");
    }

    @Test void a_new_world_starts_a_new_picture() {
        fullScan();
        game.worldIdentity = new Object();
        game.map = (x, z) -> MapView.UNLOADED;
        map.tick(ctx, cfg);
        assertEquals(MinimapModule.UNLOADED_COLOR, pixel(0, 0), "nothing of the old world stays");
    }
}
