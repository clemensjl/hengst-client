package io.github.clemensjl.hengst.mod.common.feature.tweaks;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.feature.DefaultKey;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import java.nio.file.Paths;
import org.junit.jupiter.api.Test;

/** M4: zoom (23), freelook (24), hitbox options (36) and static FOV (39); every query is vanilla while inactive. */
class CameraTweaksTest {
    @Test void zoom_divides_the_fov_and_the_mouse_while_its_key_is_held() {
        ZoomTweak zoom = new ZoomTweak();
        assertEquals("zoom", zoom.id());
        assertEquals(23, zoom.number());
        assertEquals(1, zoom.keys().size());
        KeySpec key = zoom.keys().get(0);
        assertEquals("zoom.hold", key.id());
        assertEquals(KeySpec.Mode.HOLD, key.mode());
        assertEquals(DefaultKey.NONE, key.defaultKey());
        assertEquals("hengst.hint.zoom", zoom.hintKey());
        for (GameVersion v : GameVersion.values()) assertTrue(zoom.supports(v), v.id());

        Profile p = new Profile();
        TweakSupport.entry(p, zoom);
        TweakSupport.apply(zoom, p);
        assertEquals(70f, zoom.fov(70f));
        assertEquals(1.0, zoom.mouseScale());
        zoom.onKey(0, true, 0L);
        assertTrue(zoom.zooming());
        assertEquals(17.5f, zoom.fov(70f), 1e-4f, "factor 4 by default");
        assertEquals(0.25, zoom.mouseScale(), 1e-9);
        p.module("zoom").setOption("factor", 10);
        p.module("zoom").setOption("slow_mouse", false);
        TweakSupport.apply(zoom, p);
        assertEquals(7f, zoom.fov(70f), 1e-4f);
        assertEquals(1.0, zoom.mouseScale());
        zoom.onKey(0, false, 0L);
        assertFalse(zoom.zooming());
        assertEquals(70f, zoom.fov(70f));
    }

    @Test void zoom_lets_go_when_locked_or_switched_off() {
        ZoomTweak zoom = new ZoomTweak();
        Profile p = new Profile();
        TweakSupport.entry(p, zoom);
        TweakSupport.apply(zoom, p);
        zoom.onKey(0, true, 0L);
        TweakSupport.apply(zoom, p, GameVersion.V1_8_9, TweakSupport.LOCK_ALL);
        assertEquals(70f, zoom.fov(70f), "a lock: vanilla");
        zoom.onGateChanged(false);
        TweakSupport.apply(zoom, p);
        assertFalse(zoom.zooming(), "the press before the lock is gone");
        zoom.onKey(0, true, 0L);
        p.module("zoom").setEnabled(false);
        TweakSupport.apply(zoom, p);
        assertFalse(zoom.zooming());
        assertEquals(70f, zoom.fov(70f));
    }

    @Test void static_fov_pins_the_modifier_to_one() {
        StaticFovTweak fov = new StaticFovTweak();
        assertEquals("static_fov", fov.id());
        assertEquals(39, fov.number());
        Profile p = new Profile();
        assertEquals(1.15f, fov.fovModifier(1.15f));
        TweakSupport.entry(p, fov);
        TweakSupport.apply(fov, p);
        assertEquals(1.0f, fov.fovModifier(1.15f));
        assertEquals(1.0f, fov.fovModifier(0.8f));
        TweakSupport.apply(fov, p, GameVersion.V26_3, TweakSupport.LOCK_ALL);
        assertEquals(1.15f, fov.fovModifier(1.15f));
    }

    @Test void freelook_turns_its_own_camera_from_the_players_view_and_snaps_back() {
        FreelookTweak look = new FreelookTweak();
        assertEquals("freelook", look.id());
        assertEquals(24, look.number());
        assertEquals("freelook.hold", look.keys().get(0).id());
        assertEquals(KeySpec.Mode.HOLD, look.keys().get(0).mode());
        assertEquals(DefaultKey.NONE, look.keys().get(0).defaultKey());
        assertEquals("hengst.hint.freelook", look.hintKey());
        FakePlatform game = new FakePlatform(Paths.get("."));
        game.inWorld = true;
        game.playerYaw = 30f;
        game.playerPitch = 10f;
        Profile p = new Profile();
        TweakSupport.entry(p, look);
        TweakSupport.apply(look, p);

        assertFalse(look.turn(5, 5), "not held: the player turns");
        look.onKey(0, true, 0L);
        assertFalse(look.decoupled(), "decoupled from the next tick, with the player's view as start");
        look.tick(game);
        assertTrue(look.decoupled());
        assertEquals(30f, look.yaw());
        assertEquals(10f, look.pitch());
        assertTrue(look.thirdPerson());
        assertTrue(look.turn(20, -15));
        assertEquals(50f, look.yaw(), 1e-4f);
        assertEquals(-5f, look.pitch(), 1e-4f);
        assertTrue(look.turn(0, -200));
        assertEquals(-90f, look.pitch(), 1e-4f, "pitch stops at the poles like the game's");
        assertTrue(look.turn(0, 500));
        assertEquals(90f, look.pitch(), 1e-4f);
        assertTrue(look.turn(Double.NaN, Double.POSITIVE_INFINITY), "consumed, but a broken delta changes nothing");
        assertEquals(50f, look.yaw(), 1e-4f);
        assertEquals(90f, look.pitch(), 1e-4f);
        game.playerYaw = 99f;
        look.tick(game);
        assertEquals(50f, look.yaw(), 1e-4f, "the start is taken once per press");

        look.onKey(0, false, 0L);
        assertFalse(look.decoupled());
        assertFalse(look.thirdPerson());
        assertFalse(look.turn(1, 1));

        p.module("freelook").setOption("third_person", false);
        TweakSupport.apply(look, p);
        look.onKey(0, true, 0L);
        look.tick(game);
        assertTrue(look.decoupled());
        assertFalse(look.thirdPerson());
        look.onGateChanged(false);
        assertFalse(look.decoupled(), "a lock ends it at once");
    }

    @Test void freelook_is_vanilla_while_locked_even_if_held() {
        FreelookTweak look = new FreelookTweak();
        FakePlatform game = new FakePlatform(Paths.get("."));
        game.inWorld = true;
        Profile p = new Profile();
        TweakSupport.entry(p, look);
        TweakSupport.apply(look, p);
        look.onKey(0, true, 0L);
        look.tick(game);
        TweakSupport.apply(look, p, GameVersion.V1_21_11, TweakSupport.LOCK_ALL);
        assertFalse(look.decoupled());
        assertFalse(look.turn(1, 1));
        assertFalse(look.thirdPerson());
    }

    @Test void hitboxes_filter_by_kind_and_recolour_only_while_active() {
        HitboxTweak boxes = new HitboxTweak();
        assertEquals("hitboxes", boxes.id());
        assertEquals(36, boxes.number());
        Profile p = new Profile();
        for (int kind = 0; kind < 3; kind++) assertTrue(boxes.shown(kind));
        assertEquals(0xFFFFFFFF, boxes.boxColor(0xFFFFFFFF));
        TweakSupport.entry(p, boxes);
        TweakSupport.apply(boxes, p);
        assertEquals(0xFF00FF00, boxes.boxColor(0xFF00FF00), "colour 'game' keeps the game's colours");
        assertTrue(boxes.eyeHeight());
        assertTrue(boxes.lookLine());
        p.module("hitboxes").setOption("colour", "red");
        p.module("hitboxes").setOption("players", false);
        p.module("hitboxes").setOption("others", false);
        p.module("hitboxes").setOption("eye_height", false);
        p.module("hitboxes").setOption("look_line", false);
        TweakSupport.apply(boxes, p);
        assertEquals(0xFFFF0000, boxes.boxColor(0xFFFFFFFF));
        p.module("hitboxes").setOption("colour", "white");
        TweakSupport.apply(boxes, p);
        assertEquals(0xFFFFFFFF, boxes.boxColor(0xFF00FF00), "white also paints the server copy's green box");
        p.module("hitboxes").setOption("colour", "red");
        TweakSupport.apply(boxes, p);
        assertFalse(boxes.shown(HitboxTweak.KIND_PLAYER));
        assertTrue(boxes.shown(HitboxTweak.KIND_MOB));
        assertFalse(boxes.shown(HitboxTweak.KIND_OTHER));
        assertFalse(boxes.shown(7), "unknown kinds count as other");
        assertFalse(boxes.eyeHeight());
        assertFalse(boxes.lookLine());
        TweakSupport.apply(boxes, p, GameVersion.V1_8_9, TweakSupport.LOCK_ALL);
        assertTrue(boxes.shown(HitboxTweak.KIND_PLAYER));
        assertEquals(0xFFFFFFFF, boxes.boxColor(0xFFFFFFFF));
        assertTrue(boxes.eyeHeight());
        assertTrue(boxes.lookLine());
    }
}
