package io.github.clemensjl.hengst.mod.legacy;

import static org.junit.jupiter.api.Assertions.assertDoesNotThrow;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNotSame;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.FeatureCatalog;
import io.github.clemensjl.hengst.mod.common.feature.DefaultKey;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.OverlaysTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import io.github.clemensjl.hengst.mod.common.platform.InputView;
import io.github.clemensjl.hengst.mod.common.platform.Platform;
import io.github.clemensjl.hengst.mod.common.platform.TimeSource;
import io.github.clemensjl.hengst.mod.common.platform.UiKey;
import io.github.clemensjl.hengst.mod.common.platform.UiScreen;
import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.hud.TextHudModule;
import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.ui.Widget;
import java.lang.management.ManagementFactory;
import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.EnumSet;
import java.util.List;
import net.minecraft.client.option.KeyBinding;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** What belongs to the adapter itself; start and failure handling of the guard are tested in common. */
class HengstLegacyModTest {
    @AfterEach
    void reset() {
        HengstLegacyMod.ENABLED = false;
    }

    @Test
    void aRuntimeExceptionInAHookKeepsTheModRunning() {
        HengstLegacyMod.ENABLED = true;
        // No core in the unit test: the hook bodies fail with a NullPointerException, which the guard absorbs.
        assertDoesNotThrow(HengstLegacyMod::onFrame);
        assertDoesNotThrow(HengstLegacyMod::onFrame);
        assertTrue(HengstLegacyMod.ENABLED);
    }

    @Test
    void aHookRegistrationThatFailsLeavesTheModInert() {
        // A renamed or missing API member surfaces as a LinkageError while the listeners are registered.
        assertFalse(HengstLegacyMod.registerHooks(() -> {
            throw new NoSuchMethodError("renamed API member");
        }));
        assertFalse(HengstLegacyMod.registerHooks(() -> {
            throw new IllegalStateException("registry closed");
        }));
        assertFalse(HengstLegacyMod.ENABLED);
        int[] ran = new int[1];
        assertTrue(HengstLegacyMod.registerHooks(() -> ran[0]++));
        assertEquals(1, ran[0]);
    }

    @Test
    void hooksNeverThrowIntoTheGame() {
        // No core (start failed or not started): the hook bodies catch what the missing core causes.
        assertDoesNotThrow(HengstLegacyMod::onFrame);
        assertDoesNotThrow(() -> HengstLegacyMod.onMouseButton(0, true));
    }

    @Test
    void stopWritesPendingChangesEvenAfterAHookFailureSwitchedTheModOff(@TempDir Path dir) throws Exception {
        UiScreen[] opened = new UiScreen[1];
        HengstCore core = HengstLegacyMod.GUARD.start(() -> workingPlatform(dir, opened), TimeSource.SYSTEM);
        core.onOpenSettingsKey();
        opened[0].render(CANVAS, 0, 0, 0f);
        int[] fps = featureSwitch(opened[0], "fps");
        opened[0].mouseClicked(fps[0], fps[1], 0);                 // the FPS switch: a change waiting to be saved
        Path profile = dir.resolve("hengst/profiles/default.json");
        assertFalse(Files.exists(profile));
        HengstLegacyMod.ENABLED = true;
        assertTrue(HengstLegacyMod.GUARD.hookFailed(HengstLegacyMod.SITE_HUD, new NoSuchMethodError("DrawableHelper.fill")));
        HengstLegacyMod.ENABLED = false;                                      // what the hook does on true
        HengstLegacyMod.stopCore(core);
        assertTrue(Files.exists(profile));
    }

    @Test
    void stopWithoutACoreDoesNothing() {
        assertDoesNotThrow(() -> HengstLegacyMod.stopCore(null));
    }

    @Test
    void aLinkageErrorInAHookDisablesTheMod() {
        HengstLegacyMod.ENABLED = true;
        HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_FRAME, new NoSuchMethodError("Minecraft.level"));
        assertFalse(HengstLegacyMod.ENABLED);
    }

    @Test
    void aRuntimeExceptionInAHookDoesNotDisableTheMod() {
        HengstLegacyMod.ENABLED = true;
        HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_FRAME, new IllegalStateException("test"));
        assertTrue(HengstLegacyMod.ENABLED);
    }

    @Test
    void theSettingsKeyDoesNothingWhileAnotherScreenIsOpenAndWorksAfterARelease(@TempDir Path dir) {
        UiScreen[] opened = new UiScreen[1];
        HengstCore core = HengstCore.start(workingPlatform(dir, opened), TimeSource.SYSTEM);
        KeyBinding[] maps = mappings(core);
        opened[0] = OTHER_SCREEN;                                  // a game screen such as chat is open
        press(maps[0]);
        LegacyKeys.dispatch(core, maps);
        assertSame(OTHER_SCREEN, opened[0]);
        release(maps[0]);
        LegacyKeys.dispatch(core, maps);
        opened[0] = null;                                          // the screen closed
        LegacyKeys.dispatch(core, maps);
        assertNull(opened[0], "the press with the screen open does not fire later");
        press(maps[0]);
        LegacyKeys.dispatch(core, maps);
        assertNotNull(opened[0]);
        assertNotSame(OTHER_SCREEN, opened[0]);
    }

    @Test
    void dispatchReportsChangesOnlyAndAHeldKeyOnce(@TempDir Path dir) {
        KeyFeature f = new KeyFeature();
        HengstCore core = startWithKeys(dir, new UiScreen[1], f);
        KeyBinding[] maps = mappings(core);
        KeyBinding hold = maps[maps.length - 2];
        press(hold);
        LegacyKeys.dispatch(core, maps);
        LegacyKeys.dispatch(core, maps);                           // still down, no click: nothing
        KeyBinding.onKeyPressed(hold.getCode());                   // a second press while held
        LegacyKeys.dispatch(core, maps);
        assertEquals(Arrays.asList("0 down"), f.events);
        release(hold);
        LegacyKeys.dispatch(core, maps);
        LegacyKeys.dispatch(core, maps);
        assertEquals(Arrays.asList("0 down", "0 up"), f.events);
    }

    @Test
    void aTapWithinOneTickIsAPressAndARelease(@TempDir Path dir) {
        KeyFeature f = new KeyFeature();
        HengstCore core = startWithKeys(dir, new UiScreen[1], f);
        KeyBinding[] maps = mappings(core);
        KeyBinding hold = maps[maps.length - 2];
        press(hold);
        release(hold);
        LegacyKeys.dispatch(core, maps);
        assertEquals(Arrays.asList("0 down", "0 up"), f.events);
    }

    @Test
    void aPressKeyWithAScreenOpenDoesNothing(@TempDir Path dir) {
        KeyFeature f = new KeyFeature();
        UiScreen[] opened = new UiScreen[1];
        HengstCore core = startWithKeys(dir, opened, f);
        KeyBinding[] maps = mappings(core);
        core.onOpenSettingsKey();                                  // a screen is open (as with chat)
        assertNotNull(opened[0]);
        press(maps[maps.length - 1]);
        LegacyKeys.dispatch(core, maps);
        assertTrue(f.events.isEmpty());
    }

    @Test
    void losingTheWindowFocusReleasesAHeldHoldKey(@TempDir Path dir) {
        KeyFeature f = new KeyFeature();
        HengstCore core = startWithKeys(dir, new UiScreen[1], f);
        KeyBinding[] maps = mappings(core);
        KeyBinding hold = maps[maps.length - 2];
        LegacyKeys.focus(core, maps, true);
        press(hold);
        LegacyKeys.dispatch(core, maps);
        LegacyKeys.focus(core, maps, false);
        assertEquals(Arrays.asList("0 down", "0 up"), f.events);
        LegacyKeys.focus(core, maps, false);
        LegacyKeys.dispatch(core, maps);                           // the mapping still reads down: no new press
        LegacyKeys.focus(core, maps, true);
        LegacyKeys.dispatch(core, maps);
        assertEquals(Arrays.asList("0 down", "0 up"), f.events);
        release(hold);
        LegacyKeys.dispatch(core, maps);
        press(hold);
        LegacyKeys.dispatch(core, maps);
        assertEquals(Arrays.asList("0 down", "0 up", "0 down"), f.events);
    }

    @Test
    void aFocusLossReleaseComesAfterAPressOfTheSameTick(@TempDir Path dir) {
        KeyFeature f = new KeyFeature();
        HengstCore core = startWithKeys(dir, new UiScreen[1], f);
        FakeKey[] maps = fakes(core);
        FakeKey hold = maps[maps.length - 2];
        LegacyKeys.tick(core, maps, true);
        hold.clicks = 1;                                           // pressed in the tick the window loses focus
        hold.down = true;
        LegacyKeys.tick(core, maps, false);
        assertEquals(Arrays.asList("0 down", "0 up"), f.events);
        LegacyKeys.tick(core, maps, false);                            // still reads down: the forced release is final
        LegacyKeys.tick(core, maps, true);
        assertEquals(Arrays.asList("0 down", "0 up"), f.events);
    }

    @Test
    void aThrowingFeatureInTheKeyCatalogLeavesTheModInert() {
        KeyBinding[] before = LegacyKeys.bindings();
        boolean[] platformCreated = new boolean[1];
        HengstCore core = assertDoesNotThrow(() -> HengstLegacyMod.start(() -> new ThrowingFeature().keys(), LegacyKeys::code,
                () -> {
                    platformCreated[0] = true;
                    return null;
                }));
        assertNull(core);
        assertFalse(platformCreated[0], "the core is not started");
        assertSame(before, LegacyKeys.bindings(), "no binding array assigned");
    }

    @Test
    void anUnmappedDefaultKeyLeavesTheModInert() {
        KeyBinding[] before = LegacyKeys.bindings();
        boolean[] platformCreated = new boolean[1];
        List<KeyBinding> registered = new ArrayList<>();
        HengstCore core = assertDoesNotThrow(() -> HengstLegacyMod.start(() -> FeatureCatalog.keys(GameVersion.V1_8_9), key -> {
            throw new IllegalArgumentException("no key code for " + key);
        }, m -> {
            registered.add(m);
            return m;
        }, () -> {
            platformCreated[0] = true;
            return null;
        }));
        assertNull(core);
        assertFalse(platformCreated[0], "the core is not started");
        assertTrue(registered.isEmpty(), "every key code is computed before the first registration");
        assertSame(before, LegacyKeys.bindings(), "no binding array assigned");
    }

    @Test
    void aHelperThatThrowsAfterTheFirstBindingAssignsNoBindingsAndLeavesTheModInert() {
        KeyBinding[] before = LegacyKeys.bindings();
        boolean[] platformCreated = new boolean[1];
        List<KeyBinding> registered = new ArrayList<>();
        HengstCore core = assertDoesNotThrow(() -> HengstLegacyMod.start(() -> FeatureCatalog.keys(GameVersion.V1_8_9),
                LegacyKeys::code, m -> {
                    if (!registered.isEmpty()) {
                        throw new IllegalArgumentException("Attempted to register two key bindings with equal ID: "
                                + m.getTranslationKey());
                    }
                    registered.add(m);
                    return m;
                }, () -> {
                    platformCreated[0] = true;
                    return null;
                }));
        assertNull(core);
        assertEquals(1, registered.size(), "the first binding went through the helper");
        assertFalse(platformCreated[0], "the core is not started");
        assertSame(before, LegacyKeys.bindings(), "no binding array assigned after a partial registration");
    }

    @Test
    void a_hold_key_held_through_a_focus_loss_allocates_nothing(@TempDir Path dir) {
        KeyFeature f = new KeyFeature(true);
        HengstCore core = startWithKeys(dir, new UiScreen[1], f);
        FakeKey[] maps = fakes(core);
        FakeKey hold = maps[maps.length - 2];
        for (int i = 0; i < 2000; i++) {
            heldThroughFocusLoss(core, maps, hold, f);             // warm up
        }
        f.downs = 0;
        f.ups = 0;
        int releasedByFocus = 0;
        com.sun.management.ThreadMXBean mx = (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
        long before = mx.getThreadAllocatedBytes(Thread.currentThread().getId());
        for (int i = 0; i < 1000; i++) {
            releasedByFocus += heldThroughFocusLoss(core, maps, hold, f);
        }
        long allocated = mx.getThreadAllocatedBytes(Thread.currentThread().getId()) - before;
        assertEquals(1000, f.downs, "a press of the held HOLD key per cycle");
        assertEquals(1000, releasedByFocus, "its release, sent by the focus loss while the key still reads pressed");
        assertEquals(1000, f.ups, "no second release when the key then reads up");
        assertTrue(allocated < 2048, "allocated " + allocated + " bytes");
    }

    /**
     * The HOLD key pressed and held, the focus lost while it still reads pressed, then the key released; returns the
     * releases the focus-loss tick delivered.
     */
    private static int heldThroughFocusLoss(HengstCore core, FakeKey[] maps, FakeKey hold, KeyFeature f) {
        hold.clicks = 1;
        hold.down = true;
        LegacyKeys.tick(core, maps, true);
        int ups = f.ups;
        LegacyKeys.tick(core, maps, false);
        int released = f.ups - ups;
        hold.down = false;
        LegacyKeys.tick(core, maps, true);
        return released;
    }

    @Test
    void the_press_deliver_and_focus_paths_allocate_nothing(@TempDir Path dir) {
        KeyFeature f = new KeyFeature(true);
        HengstCore core = startWithKeys(dir, new UiScreen[1], f);
        FakeKey[] maps = fakes(core);
        for (int i = 0; i < 2000; i++) {
            tapAndTick(core, maps, i);                             // warm up
        }
        f.downs = 0;
        f.ups = 0;
        com.sun.management.ThreadMXBean mx = (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
        long before = mx.getThreadAllocatedBytes(Thread.currentThread().getId());
        for (int i = 0; i < 1000; i++) {
            tapAndTick(core, maps, i);
        }
        long allocated = mx.getThreadAllocatedBytes(Thread.currentThread().getId()) - before;
        assertEquals(2000, f.downs, "a press of the HOLD and the PRESS key every tick");
        assertEquals(1000, f.ups, "a release of the HOLD key every tick");
        assertTrue(allocated < 2048, "allocated " + allocated + " bytes");
    }

    /** A click on the HOLD and the PRESS key, released in the same tick; the focus is lost every second tick. */
    private static void tapAndTick(HengstCore core, FakeKey[] maps, int i) {
        maps[maps.length - 2].clicks = 1;
        maps[maps.length - 1].clicks = 1;
        LegacyKeys.tick(core, maps, (i & 1) == 0);
    }

    @Test
    void key_dispatch_allocates_nothing(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        KeyBinding[] maps = mappings(core);
        for (int i = 0; i < 2000; i++) {
            LegacyKeys.dispatch(core, maps);                       // warm up
        }
        com.sun.management.ThreadMXBean mx = (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
        long before = mx.getThreadAllocatedBytes(Thread.currentThread().getId());
        for (int i = 0; i < 2000; i++) {
            LegacyKeys.dispatch(core, maps);
        }
        long allocated = mx.getThreadAllocatedBytes(Thread.currentThread().getId()) - before;
        assertTrue(allocated < 2048, "allocated " + allocated + " bytes");   // an iterator per call: over 60 KB
    }

    private static final String[] WORLD = {"fullbright", "block_outline", "item_physics", "particles", "time",
            "weather", "tnt_countdown", "chunk_borders"};

    private static void press(HengstCore core, String id) {
        int key = keyIndex(core, id);
        core.onFeatureKey(key, true);
        core.onFeatureKey(key, false);
    }

    @Test
    void world_hooks_answer_the_game_unless_their_tweak_runs(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        HengstLegacyMod.ENABLED = true;
        try {
            for (HengstCore c : new HengstCore[] {core, null}) {
                assertFalse(LegacyWorld.nightVisionOn(c, false));
                assertTrue(LegacyWorld.nightVisionOn(c, true));
                assertEquals(0.2f, LegacyWorld.nightVision(c, 0.2f));
                assertEquals(0x66000000, LegacyWorld.outlineColor(c, 0x66000000));
                assertEquals(0.5f, LegacyWorld.bobSin(c, 0.5f));
                assertEquals(90f, LegacyWorld.itemSpin(c, 90f, 1f));
                assertFalse(LegacyWorld.itemFlat(c, false));
                assertEquals(3.3f, LegacyWorld.itemLift(c, 3.3f, false, 3f));
                assertTrue(LegacyWorld.keepParticle(c, false));
                assertEquals(1234L, LegacyWorld.dayTime(c, 1234L));
                assertEquals(0.4f, LegacyWorld.rain(c, 0.4f));
                assertEquals(0.1f, LegacyWorld.thunder(c, 0.1f));
                assertNull(LegacyWorld.tntLabel(c, 80));
                LegacyWorld.chunkBorders(c, false);
                assertFalse(LegacyWorld.bordersShown(c, false));
            }
            for (String id : WORLD) setEnabled(core, id, true);
            core.activeProfile().module("particles").setOption("amount", 0);
            core.activeProfile().module("weather").setOption("weather", "rain");
            core.activeProfile().module("fullbright").setOption("strength", 50);
            core.applyConfigForTest();
            HengstLegacyMod.ENABLED = false;
            assertFalse(LegacyWorld.nightVisionOn(core, false), "mod off: the game's values");
            assertTrue(LegacyWorld.keepParticle(core, false));
            HengstLegacyMod.ENABLED = true;
            assertTrue(LegacyWorld.nightVisionOn(core, false), "fullbright makes the lightmap use night vision");
            assertEquals(0.5f, LegacyWorld.nightVision(core, 0f), 1e-6f);
            assertEquals(0.8f, LegacyWorld.nightVision(core, 0.8f), "a stronger potion stays");
            assertEquals(0x66FF0000, LegacyWorld.outlineColor(core, 0x66FF0000));
            assertEquals(-1f, LegacyWorld.bobSin(core, 0.5f));
            assertEquals((float) Math.toDegrees(1.0), LegacyWorld.itemSpin(core, 90f, 1f), 1e-4f,
                    "the hover height (radians) as a fixed angle in degrees");
            assertTrue(LegacyWorld.itemFlat(core, false));
            assertFalse(LegacyWorld.itemFlat(core, true));
            assertEquals(3f + LegacyWorld.FLAT_LIFT, LegacyWorld.itemLift(core, 3.3f, false, 3f), 1e-6f);
            assertEquals(3.3f, LegacyWorld.itemLift(core, 3.3f, true, 3f), "a block keeps the game's lift");
            assertFalse(LegacyWorld.keepParticle(core, false));
            assertTrue(LegacyWorld.keepParticle(core, true), "the pickup animation is not an effect");
            assertEquals(6_000L, LegacyWorld.dayTime(core, 1234L));
            assertEquals(1f, LegacyWorld.rain(core, 0f));
            assertEquals(0f, LegacyWorld.thunder(core, 0.7f));
            assertEquals("§a4.0", LegacyWorld.tntLabel(core, 80));
            assertEquals("§e1.5", LegacyWorld.tntLabel(core, 30));
            assertEquals("§c0.5", LegacyWorld.tntLabel(core, 10));
            assertEquals("§a60.0+", LegacyWorld.tntLabel(core, 99_999));
            assertSame(LegacyWorld.tntLabel(core, 80), LegacyWorld.tntLabel(core, 80), "one string per value");

            assertFalse(LegacyWorld.bordersShown(core, false), "hidden until the key is pressed");
            press(core, "chunk_borders.toggle");
            LegacyWorld.chunkBorders(core, false);
            assertTrue(LegacyWorld.bordersShown(core, false));
            assertFalse(LegacyWorld.bordersShown(core, true), "never drawn while debug info is reduced");
            LegacyWorld.chunkBorders(core, false);
            assertTrue(LegacyWorld.bordersShown(core, false), "once per press");
            press(core, "chunk_borders.toggle");
            LegacyWorld.chunkBorders(core, true);
            assertTrue(LegacyWorld.bordersShown(core, false), "a press while reduced is refused");
            press(core, "chunk_borders.toggle");
            LegacyWorld.chunkBorders(core, false);
            assertFalse(LegacyWorld.bordersShown(core, false), "the next press hides them");
            press(core, "chunk_borders.toggle");
            LegacyWorld.chunkBorders(core, false);
            setEnabled(core, "chunk_borders", false);
            assertFalse(LegacyWorld.bordersShown(core, false), "switched off: not drawn");
        } finally {
            for (String id : WORLD) setEnabled(core, id, false);
            LegacyWorld.chunkBorders(core, false);
        }
    }

    @Test
    void world_hooks_allocate_nothing(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        HengstLegacyMod.ENABLED = true;
        try {
            for (String id : WORLD) setEnabled(core, id, true);
            for (int i = 0; i < 20_000; i++) worldQueries(core, i);
            com.sun.management.ThreadMXBean mx =
                    (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
            long before = mx.getThreadAllocatedBytes(Thread.currentThread().getId());
            for (int i = 0; i < 20_000; i++) worldQueries(core, i);
            long allocated = mx.getThreadAllocatedBytes(Thread.currentThread().getId()) - before;
            // The JIT adds a one-off of a few KB (see tweak_hooks_allocate_nothing); one allocation per call
            // would be over 300 KB.
            assertTrue(allocated < 16_384, "allocated " + allocated + " bytes");
        } finally {
            for (String id : WORLD) setEnabled(core, id, false);
            LegacyWorld.chunkBorders(core, false);
        }
    }

    private static void worldQueries(HengstCore core, int i) {
        float f = LegacyWorld.nightVision(core, 0f) + LegacyWorld.outlineColor(core, 0x66000000)
                + LegacyWorld.bobSin(core, 0.5f) + LegacyWorld.itemSpin(core, 1f, 2f)
                + LegacyWorld.itemLift(core, 0.3f, i % 2 == 0, 0f)
                + LegacyWorld.dayTime(core, i) + LegacyWorld.rain(core, 0f) + LegacyWorld.thunder(core, 0f);
        f += LegacyWorld.nightVisionOn(core, false) ? 1 : 0;
        f += LegacyWorld.keepParticle(core, false) ? 1 : 0;
        f += LegacyWorld.itemFlat(core, false) ? 1 : 0;
        f += LegacyWorld.tntLabel(core, i % 81).length();
        LegacyWorld.chunkBorders(core, false);
        f += LegacyWorld.bordersShown(core, false) ? 1 : 0;
        sink += (int) f;
    }

    // ----- M7: LegacyRender -----

    private static final String[] RENDER = {"motion_blur", "glint_color", "menu_blur"};

    @Test
    void render_hooks_answer_the_game_unless_their_tweak_runs(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        HengstLegacyMod.ENABLED = true;
        try {
            for (HengstCore c : new HengstCore[] {core, null}) {
                assertEquals(0f, LegacyRender.motionBlend(c));
                assertEquals(-8372020, LegacyRender.itemGlint(c, -8372020));
                for (int ch = 0; ch < 3; ch++) assertEquals(1f, LegacyRender.armorGlintFactor(c, ch));
                assertEquals(0, LegacyRender.menuBlurRadius(c), "1.8.9 has no menu blur of its own");
                assertEquals(3, LegacyRender.guiScale(c, 3));
                assertDoesNotThrow(() -> LegacyRender.afterWorld(null, c), "off: the client is not touched");
                assertDoesNotThrow(() -> LegacyRender.blurBehindScreen(null, c), "off: the client is not touched");
            }
            for (String id : RENDER) setEnabled(core, id, true);
            core.activeProfile().module("motion_blur").setOption("strength", "low");
            core.activeProfile().module("glint_color").setOption("colour", "red");
            core.activeProfile().module("menu_blur").setOption("blur", 4);
            core.activeProfile().module("menu_blur").setOption("gui_scale", "auto");
            core.applyConfigForTest();
            HengstLegacyMod.ENABLED = false;
            assertEquals(0f, LegacyRender.motionBlend(core), "mod off: the game's values");
            assertEquals(-8372020, LegacyRender.itemGlint(core, -8372020));
            assertEquals(0, LegacyRender.menuBlurRadius(core));
            assertEquals(3, LegacyRender.guiScale(core, 3));
            HengstLegacyMod.ENABLED = true;
            assertEquals(0.5f, LegacyRender.motionBlend(core), 1e-6f);
            assertEquals(0xFFE02020, LegacyRender.itemGlint(core, -8372020), "red, the game's alpha");
            assertEquals(0xE0 / 128f, LegacyRender.armorGlintFactor(core, 0), 1e-6f);
            assertEquals(0x20 / 64f, LegacyRender.armorGlintFactor(core, 1), 1e-6f);
            assertEquals(0x20 / 204f, LegacyRender.armorGlintFactor(core, 2), 1e-6f);
            assertEquals(8f, LegacyRender.menuBlurRadius(core), "twice the blur: the game's blur shader at 20 is 10");
            assertEquals(0, LegacyRender.guiScale(core, 3), "auto");
            core.activeProfile().module("menu_blur").setOption("blur", 0);
            core.applyConfigForTest();
            assertEquals(0, LegacyRender.menuBlurRadius(core), "0: no blur");
        } finally {
            for (String id : RENDER) setEnabled(core, id, false);
        }
    }

    @Test
    void the_gui_scale_change_rebuilds_an_open_screen_once(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        int[] resizes = new int[1];
        Runnable resize = () -> resizes[0]++;
        HengstLegacyMod.ENABLED = true;
        try {
            LegacyRender.guiScaleTick(core, 2, resize);
            LegacyRender.guiScaleTick(core, 2, resize);
            int base = resizes[0];
            assertTrue(base <= 1, "at most one resize to settle the state left by other tests");
            setEnabled(core, "menu_blur", true);
            core.activeProfile().module("menu_blur").setOption("gui_scale", "4");
            core.applyConfigForTest();
            LegacyRender.guiScaleTick(core, 2, resize);
            LegacyRender.guiScaleTick(core, 2, resize);
            assertEquals(base + 1, resizes[0], "once per change of the mod's value");
            LegacyRender.guiScaleTick(core, 3, resize);
            assertEquals(base + 1, resizes[0], "the game's own change: the game rebuilds its screen");
            setEnabled(core, "menu_blur", false);
            LegacyRender.guiScaleTick(core, 3, resize);
            assertEquals(base + 2, resizes[0], "switched off: back to the game's scale");
        } finally {
            setEnabled(core, "menu_blur", false);
        }
    }

    @Test
    void render_hooks_allocate_nothing(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        Runnable resize = () -> sink++;
        HengstLegacyMod.ENABLED = true;
        try {
            for (String id : RENDER) setEnabled(core, id, true);
            for (int i = 0; i < 20_000; i++) renderQueries(core, i, resize);
            com.sun.management.ThreadMXBean mx =
                    (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
            long before = mx.getThreadAllocatedBytes(Thread.currentThread().getId());
            for (int i = 0; i < 20_000; i++) renderQueries(core, i, resize);
            long allocated = mx.getThreadAllocatedBytes(Thread.currentThread().getId()) - before;
            // The JIT adds a one-off of a few KB (see tweak_hooks_allocate_nothing); one allocation per call
            // would be over 300 KB.
            assertTrue(allocated < 16_384, "allocated " + allocated + " bytes");
        } finally {
            for (String id : RENDER) setEnabled(core, id, false);
        }
    }

    private static void renderQueries(HengstCore core, int i, Runnable resize) {
        float f = LegacyRender.motionBlend(core) + LegacyRender.itemGlint(core, -8372020)
                + LegacyRender.armorGlintFactor(core, i % 3) + LegacyRender.menuBlurRadius(core)
                + LegacyRender.guiScale(core, i % 5);
        LegacyRender.guiScaleTick(core, 2, resize);
        sink += (int) f;
    }

    @Test
    void mixins_declare_require_one() throws Exception {
        assertEquals(Arrays.asList("ArmorGlintMixin", "AttackMixin", "BlockSwingMixin", "BossBarMixin", "CameraMixin",
                "ChunkBordersMixin", "CrosshairMixin",
                "FireOverlayMixin", "GuiScaleMixin", "HitboxMixin", "HurtTintMixin", "InGameHudMixin",
                "ItemEntityRendererMixin", "ItemGlintMixin",
                "KeyBindingAccessor", "KeyBindingMixin", "LightmapMixin", "MenuBlurMixin", "MinecraftClientMixin",
                "MotionBlurMixin", "OutlineMixin",
                "ParticleManagerMixin", "PlayerListHudMixin", "PumpkinMixin", "ResourceReloadMixin",
                "ScoreboardMixin", "ScreenMixin", "ShaderEffectAccessor", "StatusBarsMixin", "TntRendererMixin",
                "WorldMixin",
                // M6
                "ChatHudMixin", "ChatScreenMixin", "ClientPlayNetworkHandlerMixin", "LivingEntityRendererMixin",
                "PlayerListHudNamesMixin"), MixinConfig.clientMixins());
        MixinConfig.assertEveryInjectorRequiresOne("io.github.clemensjl.hengst.mod.legacy.mixin");
    }

    @Test
    void shield_option_absent_on_legacy(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        assertFalse(core.overlaysTweak().options(GameVersion.V1_8_9).contains(OverlaysTweak.SHIELD_OFFSET));
        assertTrue(core.overlaysTweak().options(GameVersion.V1_8_9).contains(OverlaysTweak.FIRE_OFFSET));
    }

    @Test
    void tweak_hooks_answer_with_the_game_when_off(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        String score = "§c42";
        for (boolean enabled : new boolean[] {true, false}) {
            HengstLegacyMod.ENABLED = enabled;
            for (HengstCore c : new HengstCore[] {core, null}) {
                assertEquals(1342177280, LegacyTweaks.scoreboardBackground(c, 1342177280));
                assertSame(score, LegacyTweaks.scoreText(c, score));
                assertFalse(LegacyTweaks.bossBarHidden(c));
                assertTrue(LegacyTweaks.drawPumpkin(c));
                assertTrue(LegacyTweaks.drawFire(c));
                assertEquals(-0.3f, LegacyTweaks.fireTranslateY(c, -0.3f));
                assertEquals(13, LegacyTweaks.pingColumn(c, 13));
            }
        }
    }

    @Test
    void active_tweaks_answer_from_their_options(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        HengstLegacyMod.ENABLED = true;
        core.activeProfile().module("scoreboard").setEnabled(true);
        core.activeProfile().module("scoreboard").setOption("background", 60);
        core.activeProfile().module("scoreboard").setOption("hide_numbers", true);
        core.activeProfile().module("boss_bar").setEnabled(true);
        core.activeProfile().module("boss_bar").setOption("hidden", true);
        core.activeProfile().module("overlays").setEnabled(true);
        core.activeProfile().module("overlays").setOption("fire_offset", 0.15);
        core.applyConfigForTest();
        try {
            assertEquals(0xA0000000, LegacyTweaks.scoreboardBackground(core, 1342177280), "alpha 0x50 doubled");
            assertEquals("", LegacyTweaks.scoreText(core, "§c42"));
            assertTrue(LegacyTweaks.bossBarHidden(core));
            assertFalse(LegacyTweaks.drawPumpkin(core), "pumpkin_hidden default on");
            assertEquals(-0.45f, LegacyTweaks.fireTranslateY(core, -0.3f), 1e-6f);
            core.activeProfile().module("overlays").setOption("fire_offset", 0.2);
            core.applyConfigForTest();
            assertEquals(-0.45f, LegacyTweaks.fireTranslateY(core, -0.3f), 1e-6f, "a stored 0.2 is limited to 0.15");
        } finally {
            for (String id : new String[] {"scoreboard", "boss_bar", "overlays"}) {
                core.activeProfile().module(id).setEnabled(false);
            }
            core.applyConfigForTest();
        }
    }

    @Test
    void tweak_hooks_allocate_nothing(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        HengstLegacyMod.ENABLED = true;
        try {
            for (int round = 0; round < 2; round++) {                // off, then on
                // Warm up long enough for the JIT to settle after the switch-on: with 2000 calls round 1 saw a one-off
                // 2.3 to 3.1 KB depending on which tests ran before (no allocation per call: that would be over 30 KB).
                for (int i = 0; i < 20000; i++) {
                    tweakQueries(core);
                }
                com.sun.management.ThreadMXBean mx =
                        (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
                long before = mx.getThreadAllocatedBytes(Thread.currentThread().getId());
                for (int i = 0; i < 2000; i++) {
                    tweakQueries(core);
                }
                long allocated = mx.getThreadAllocatedBytes(Thread.currentThread().getId()) - before;
                // JIT noise as in the tests above; one allocation per call would be over 30 KB.
                assertTrue(allocated < 2048, "round " + round + ": allocated " + allocated + " bytes");
                for (String id : new String[] {"scoreboard", "boss_bar", "overlays"}) {
                    core.activeProfile().module(id).setEnabled(true);
                }
                core.applyConfigForTest();
            }
        } finally {
            for (String id : new String[] {"scoreboard", "boss_bar", "overlays"}) {
                core.activeProfile().module(id).setEnabled(false);
            }
            core.applyConfigForTest();
        }
    }

    // ----- M3: LegacyCombat -----

    private static void setEnabled(HengstCore core, String id, boolean on) {
        core.activeProfile().module(id).setEnabled(on);
        core.applyConfigForTest();
    }

    @Test
    void attacks_count_while_the_combo_runs(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        TextHudModule combo = (TextHudModule) core.registry().byId("combo");
        HengstLegacyMod.ENABLED = true;
        try {
            LegacyCombat.attack(core, 7);
            core.onClientTick();
            assertEquals("", combo.text(), "combo off: nothing counted");
            setEnabled(core, "combo", true);
            LegacyCombat.attack(core, 7);
            LegacyCombat.attack(core, 7);
            LegacyCombat.attack(null, 7);
            core.onClientTick();
            assertEquals("Combo: 2", combo.text());
            HengstLegacyMod.ENABLED = false;
            LegacyCombat.attack(core, 7);
            HengstLegacyMod.ENABLED = true;
            core.onClientTick();
            assertEquals("Combo: 2", combo.text(), "the mod switched off counts nothing");
        } finally {
            setEnabled(core, "combo", false);
        }
    }

    @Test
    void toggled_keys_are_held_and_released_once(@TempDir Path dir) {
        UiScreen[] opened = new UiScreen[1];
        HengstCore core = HengstCore.start(workingPlatform(dir, opened), TimeSource.SYSTEM);
        FakeKey sprint = new FakeKey("key.test.legacy.sprint", 240);
        FakeKey sneak = new FakeKey("key.test.legacy.sneak", 241);
        final List<String> writes = new ArrayList<>();
        LegacyCombat.DownWriter writer = (b, down) -> writes.add(b.getTranslationKey() + "=" + down);
        HengstLegacyMod.ENABLED = true;
        try {
            LegacyCombat.keys(core, sprint, sneak, writer);
            assertTrue(writes.isEmpty(), "feature off: the keys are not touched");
            setEnabled(core, "toggle_sprint", true);
            int index = keyIndex(core, "toggle_sprint.sneak");
            core.onFeatureKey(index, true);
            core.onFeatureKey(index, false);
            LegacyCombat.keys(core, sprint, sneak, writer);
            LegacyCombat.keys(core, sprint, sneak, writer);
            assertEquals(Arrays.asList("key.test.legacy.sneak=true", "key.test.legacy.sneak=true"), writes,
                    "held every tick");
            writes.clear();
            opened[0] = OTHER_SCREEN;
            LegacyCombat.keys(core, sprint, sneak, writer);
            LegacyCombat.keys(core, sprint, sneak, writer);
            assertEquals(Arrays.asList("key.test.legacy.sneak=false"), writes, "a screen releases it once");
            writes.clear();
            opened[0] = null;
            LegacyCombat.keys(core, sprint, sneak, writer);
            setEnabled(core, "toggle_sprint", false);
            LegacyCombat.keys(core, sprint, sneak, writer);
            LegacyCombat.keys(core, sprint, sneak, writer);
            assertEquals(Arrays.asList("key.test.legacy.sneak=true", "key.test.legacy.sneak=false"), writes,
                    "switched off: released once, then left alone");
        } finally {
            setEnabled(core, "toggle_sprint", false);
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

    @Test
    void hurt_tint_and_block_swing_answer_with_the_game_unless_active(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        float[] game = {1f, 0f, 0f, 0.3f};
        for (boolean enabled : new boolean[] {true, false}) {
            HengstLegacyMod.ENABLED = enabled;
            for (HengstCore c : new HengstCore[] {core, null}) {
                for (int i = 0; i < 4; i++) {
                    assertEquals(game[i], LegacyCombat.hurtTint(c, i, game[i]));
                }
                assertEquals(0f, LegacyCombat.blockSwing(c, 0f, 0.5f));
            }
        }
        HengstLegacyMod.ENABLED = true;
        try {
            setEnabled(core, "hit_color", true);
            for (int i = 0; i < 4; i++) {
                assertEquals(game[i], LegacyCombat.hurtTint(core, i, game[i]), 1e-6f, "defaults: the game's tint");
            }
            core.activeProfile().module("hit_color").setOption("colour", "aqua");
            core.activeProfile().module("hit_color").setOption("opacity", 80);
            core.applyConfigForTest();
            assertEquals(0f, LegacyCombat.hurtTint(core, 0, 1f));
            assertEquals(1f, LegacyCombat.hurtTint(core, 1, 0f));
            assertEquals(1f, LegacyCombat.hurtTint(core, 2, 0f));
            assertEquals(0.8f, LegacyCombat.hurtTint(core, 3, 0.3f), 1e-6f);

            setEnabled(core, "old_animations", true);
            assertEquals(0.5f, LegacyCombat.blockSwing(core, 0f, 0.5f), "block_hit on: the player's swing");
            core.activeProfile().module("old_animations").setOption("block_hit", false);
            core.applyConfigForTest();
            assertEquals(0f, LegacyCombat.blockSwing(core, 0f, 0.5f), "block_hit off: the game's 0");
        } finally {
            setEnabled(core, "hit_color", false);
            setEnabled(core, "old_animations", false);
        }
    }

    @Test
    void the_m3_hooks_allocate_nothing(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        FakeKey sprint = new FakeKey("key.test.legacy.sprint2", 242);
        FakeKey sneak = new FakeKey("key.test.legacy.sneak2", 243);
        LegacyCombat.DownWriter writer = (b, down) -> sink += down ? 1 : 0;
        HengstLegacyMod.ENABLED = true;
        try {
            for (String id : new String[] {"combo", "toggle_sprint", "hit_color", "old_animations"}) {
                core.activeProfile().module(id).setEnabled(true);
            }
            core.activeProfile().module("toggle_sprint").setOption("always_sprint", true);
            core.applyConfigForTest();
            for (int i = 0; i < 3000; i++) {
                combatQueries(core, sprint, sneak, writer);
            }
            com.sun.management.ThreadMXBean mx = (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
            long before = mx.getThreadAllocatedBytes(Thread.currentThread().getId());
            for (int i = 0; i < 3000; i++) {
                combatQueries(core, sprint, sneak, writer);
            }
            long allocated = mx.getThreadAllocatedBytes(Thread.currentThread().getId()) - before;
            assertTrue(allocated < 2048, "allocated " + allocated + " bytes");
        } finally {
            for (String id : new String[] {"combo", "toggle_sprint", "hit_color", "old_animations"}) {
                core.activeProfile().module(id).setEnabled(false);
            }
            core.applyConfigForTest();
            LegacyCombat.keys(core, sprint, sneak, writer); // releases the forced key: no state left for other tests
        }
    }

    @Test
    void zoom_and_static_fov_answer_the_game_unless_their_tweak_runs(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        HengstLegacyMod.ENABLED = true;
        try {
            assertEquals(70f, LegacyCamera.worldFov(core, 70f));
            assertEquals(70f, LegacyCamera.worldFov(null, 70f));
            assertEquals(1.0, LegacyCamera.mouseScale(core));
            assertEquals(1.1f, LegacyCamera.fovModifier(core, 1.1f));
            setEnabled(core, "zoom", true);
            setEnabled(core, "static_fov", true);
            core.onFeatureKey(keyIndex(core, "zoom.hold"), true);
            assertEquals(17.5f, LegacyCamera.worldFov(core, 70f), 1e-4f);
            assertEquals(0.25, LegacyCamera.mouseScale(core), 1e-9);
            assertEquals(1.0f, LegacyCamera.fovModifier(core, 1.1f));
            HengstLegacyMod.ENABLED = false;
            assertEquals(70f, LegacyCamera.worldFov(core, 70f), "mod off: the game's values");
            assertEquals(1.1f, LegacyCamera.fovModifier(core, 1.1f));
            HengstLegacyMod.ENABLED = true;
            core.onFeatureKey(keyIndex(core, "zoom.hold"), false);
            assertEquals(70f, LegacyCamera.worldFov(core, 70f));
        } finally {
            setEnabled(core, "zoom", false);
            setEnabled(core, "static_fov", false);
        }
    }

    @Test
    void freelook_takes_the_mouse_and_the_camera_while_held(@TempDir Path dir) {
        Platform platform = workingPlatform(dir, new UiScreen[1]);
        HengstCore core = HengstCore.start(platform, TimeSource.SYSTEM);
        final List<String> turns = new ArrayList<>();
        LegacyCamera.Turn record = (dx, dy) -> turns.add(dx + "," + dy);
        HengstLegacyMod.ENABLED = true;
        try {
            LegacyCamera.turn(core, 10f, 20f, record);
            assertEquals(Arrays.asList("10.0,20.0"), turns, "off: the player turns as usual");
            assertEquals(33f, LegacyCamera.cameraYaw(core, true, 33f));
            setEnabled(core, "freelook", true);
            core.onFeatureKey(keyIndex(core, "freelook.hold"), true);
            core.freelookTweak().tick(platform.game());
            turns.clear();
            LegacyCamera.turn(core, 100f, 40f, record);
            assertTrue(turns.isEmpty(), "held: the player does not turn");
            assertEquals(15f, LegacyCamera.cameraYaw(core, true, 33f), 1e-4f, "0 + 100 * 0.15");
            assertEquals(-6f, LegacyCamera.cameraPitch(core, true, 5f), 1e-4f, "1.8.9 subtracts: 0 - 40 * 0.15");
            assertEquals(33f, LegacyCamera.cameraYaw(core, false, 33f), "another camera entity: the game's");
            assertTrue(LegacyCamera.thirdPerson(core));
            core.onFeatureKey(keyIndex(core, "freelook.hold"), false);
            LegacyCamera.turn(core, 1f, 2f, record);
            assertEquals(Arrays.asList("1.0,2.0"), turns);
            assertEquals(33f, LegacyCamera.cameraYaw(core, true, 33f));
            assertFalse(LegacyCamera.thirdPerson(core));
        } finally {
            setEnabled(core, "freelook", false);
        }
    }

    @Test
    void zoom_slows_the_turn_the_player_gets(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        final List<String> turns = new ArrayList<>();
        HengstLegacyMod.ENABLED = true;
        try {
            setEnabled(core, "zoom", true);
            core.onFeatureKey(keyIndex(core, "zoom.hold"), true);
            LegacyCamera.turn(core, 8f, -4f, (dx, dy) -> turns.add(dx + "," + dy));
            assertEquals(Arrays.asList("2.0,-1.0"), turns);
            core.onFeatureKey(keyIndex(core, "zoom.hold"), false);
        } finally {
            setEnabled(core, "zoom", false);
        }
    }

    @Test
    void the_perspective_is_switched_only_while_freelook_wants_it_and_given_back() {
        LegacyCamera.PerspectiveHold hold = new LegacyCamera.PerspectiveHold();
        assertEquals(-1, hold.apply(false, 0), "never wanted: untouched");
        assertEquals(1, hold.apply(true, 0));
        assertEquals(-1, hold.apply(true, 1), "held: nothing to do");
        assertEquals(0, hold.apply(false, 1), "given back");
        assertEquals(-1, hold.apply(false, 0));
        assertEquals(-1, hold.apply(true, 2), "already third person: left alone");
        assertEquals(-1, hold.apply(false, 2), "and nothing to give back");
        assertEquals(1, hold.apply(true, 0));
        assertEquals(-1, hold.apply(false, 2), "the player changed it meanwhile: theirs wins");
    }

    @Test
    void hitbox_answers_are_the_games_unless_the_tweak_runs(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        HengstLegacyMod.ENABLED = true;
        try {
            assertTrue(LegacyCamera.hitboxShown(core, 0));
            assertEquals(-1, LegacyCamera.hitboxColor(core, -1));
            assertTrue(LegacyCamera.eyeHeightShown(core));
            assertTrue(LegacyCamera.lookLineShown(core));
            setEnabled(core, "hitboxes", true);
            core.activeProfile().module("hitboxes").setOption("colour", "red");
            core.activeProfile().module("hitboxes").setOption("players", false);
            core.activeProfile().module("hitboxes").setOption("eye_height", false);
            core.activeProfile().module("hitboxes").setOption("look_line", false);
            core.applyConfigForTest();
            assertEquals(0xFFFF0000, LegacyCamera.hitboxColor(core, -1));
            assertFalse(LegacyCamera.hitboxShown(core, 0));
            assertTrue(LegacyCamera.hitboxShown(core, 2));
            assertFalse(LegacyCamera.eyeHeightShown(core));
            assertFalse(LegacyCamera.lookLineShown(core));
        } finally {
            setEnabled(core, "hitboxes", false);
        }
        assertEquals(-1, LegacyCamera.hitboxColor(core, -1));
    }

    @Test
    void reach_is_measured_from_the_eyes(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        HengstLegacyMod.ENABLED = true;
        try {
            LegacyCombat.reach(core, 0, 1.62, 0, 1, 1.62, 0);
            assertEquals(-1.0, LegacyCombat.lastReachForTest(), "off: nothing is measured");
            setEnabled(core, "reach", true);
            LegacyCombat.reach(core, 0, 1.62, 0, 3, 1.62, 4);
            assertEquals(5.0, LegacyCombat.lastReachForTest(), 1e-9);
        } finally {
            setEnabled(core, "reach", false);
        }
    }

    @Test
    void the_m4_hooks_allocate_nothing(@TempDir Path dir) {
        Platform platform = workingPlatform(dir, new UiScreen[1]);
        HengstCore core = HengstCore.start(platform, TimeSource.SYSTEM);
        LegacyCamera.Turn turn = (dx, dy) -> sink += (int) dx;
        HengstLegacyMod.ENABLED = true;
        String[] ids = {"zoom", "freelook", "hitboxes", "static_fov", "reach"};
        try {
            for (String id : ids) {
                core.activeProfile().module(id).setEnabled(true);
            }
            core.applyConfigForTest();
            core.onFeatureKey(keyIndex(core, "zoom.hold"), true);
            core.onFeatureKey(keyIndex(core, "freelook.hold"), true);
            core.freelookTweak().tick(platform.game());
            for (int i = 0; i < 20000; i++) {
                sink += m4Frame(core, turn, i);
            }
            com.sun.management.ThreadMXBean mx = (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
            long before = mx.getThreadAllocatedBytes(Thread.currentThread().getId());
            for (int i = 0; i < 20000; i++) {
                sink += m4Frame(core, turn, i);
            }
            long allocated = mx.getThreadAllocatedBytes(Thread.currentThread().getId()) - before;
            assertTrue(allocated < 2048, "allocated " + allocated + " bytes");
        } finally {
            core.onFeatureKey(keyIndex(core, "zoom.hold"), false);
            core.onFeatureKey(keyIndex(core, "freelook.hold"), false);
            for (String id : ids) {
                core.activeProfile().module(id).setEnabled(false);
            }
            core.applyConfigForTest();
        }
    }

    private static int m4Frame(HengstCore core, LegacyCamera.Turn turn, int i) {
        LegacyCamera.turn(core, 0.5f, -0.5f, turn);
        float f = LegacyCamera.worldFov(core, 70f) + LegacyCamera.fovModifier(core, 1.1f)
                + LegacyCamera.cameraYaw(core, true, 1f) + LegacyCamera.cameraPitch(core, true, 1f)
                + LegacyCamera.hitboxColor(core, -1) + (LegacyCamera.eyeHeightShown(core) ? 1 : 0)
                + (LegacyCamera.lookLineShown(core) ? 1 : 0) + (LegacyCamera.hitboxShown(core, i % 3) ? 1 : 0);
        LegacyCombat.reach(core, 0, 1.62, 0, 2, 1.62, 0);
        return (int) f;
    }

    private static void combatQueries(HengstCore core, KeyBinding sprint, KeyBinding sneak,
            LegacyCombat.DownWriter writer) {
        LegacyCombat.attack(core, 3);
        LegacyCombat.keys(core, sprint, sneak, writer);
        sink += (int) (LegacyCombat.hurtTint(core, 0, 1f) + LegacyCombat.hurtTint(core, 3, 0.3f));
        sink += (int) LegacyCombat.blockSwing(core, 0f, 0.5f);
    }

    @Test
    void inventory_counts_one_item_over_the_slots() {
        // Items without the game's registry: two distinct item objects stand in for arrows and something else.
        net.minecraft.item.Item arrow = new net.minecraft.item.Item();
        net.minecraft.item.Item other = new net.minecraft.item.Item();
        net.minecraft.item.ItemStack[] slots = new net.minecraft.item.ItemStack[36];
        slots[0] = new net.minecraft.item.ItemStack(arrow, 64);
        slots[9] = new net.minecraft.item.ItemStack(other, 12);
        slots[35] = new net.minecraft.item.ItemStack(arrow, 5);
        assertEquals(69, LegacyItems.count(slots, arrow));
        assertEquals(12, LegacyItems.count(slots, other));
        assertEquals(0, LegacyItems.count(new net.minecraft.item.ItemStack[36], arrow));
        LegacyItems none = new LegacyItems(() -> null);
        for (int kind = 0; kind < 3; kind++) {
            assertEquals(0, none.inventoryCount(kind));
        }
    }

    private static int sink;

    private static void tweakQueries(HengstCore core) {
        sink += LegacyTweaks.scoreboardBackground(core, 1342177280);
        sink += LegacyTweaks.scoreText(core, "x").length();
        sink += LegacyTweaks.bossBarHidden(core) ? 1 : 0;
        sink += LegacyTweaks.drawPumpkin(core) ? 1 : 0;
        sink += (int) LegacyTweaks.fireTranslateY(core, -0.3f);
    }

    /**
     * A point on the switch of a feature's row in the open settings screen, from the list's own placement after a
     * render (rows, offset and indicator gutter as drawn), not from literals: the list may overflow and scroll.
     */
    private static int[] featureSwitch(UiScreen safe, String id) throws Exception {
        Object settings = field(safe, "screen");
        Object list = field(settings, "featureList");
        for (Object row : (List<?>) field(list, "widgets")) {
            Field feature;
            try {
                feature = row.getClass().getDeclaredField("feature");
            } catch (NoSuchFieldException groupHeading) {
                continue;
            }
            feature.setAccessible(true);
            if (id.equals(((Feature) feature.get(row)).id())) {
                Widget w = (Widget) row;
                int top = (Integer) field(list, "y");
                assertTrue(w.y >= top && w.y + w.h <= top + (Integer) field(list, "h"), id + " row drawn");
                return new int[] {w.x + 2, w.y + w.h / 2};
            }
        }
        throw new AssertionError("no row for " + id);
    }

    private static Object field(Object owner, String name) throws Exception {
        Field f = owner.getClass().getDeclaredField(name);
        f.setAccessible(true);
        return f.get(owner);
    }

    /** A feature with one HOLD and one PRESS key: the last two indexes of the core's key list. */
    private static final class KeyFeature extends Feature {
        final List<String> events = new ArrayList<>();
        final boolean counting;
        int downs;
        int ups;

        KeyFeature() {
            this(false);
        }

        /** {@code counting}: count instead of recording, for the allocation test. */
        KeyFeature(boolean counting) {
            super("keys", 90, FeatureGroup.HUD, EnumSet.allOf(GameVersion.class));
            this.counting = counting;
        }

        @Override
        public List<KeySpec> keys() {
            return Arrays.asList(new KeySpec("test.hold", DefaultKey.NONE, KeySpec.Mode.HOLD),
                    new KeySpec("test.press", DefaultKey.NONE, KeySpec.Mode.PRESS));
        }

        @Override
        public void onKey(int key, boolean down, long nowNanos) {
            if (counting) {
                if (down) {
                    downs++;
                } else {
                    ups++;
                }
                return;
            }
            events.add(key + (down ? " down" : " up"));
        }
    }

    /** A feature whose constructor fails, as a broken feature in the catalog would. */
    private static final class ThrowingFeature extends Feature {
        ThrowingFeature() {
            super("throwing", 91, FeatureGroup.HUD, EnumSet.allOf(GameVersion.class));
            throw new IllegalStateException("feature constructor failed");
        }
    }

    /** A key binding whose clicks and down state the test sets directly; its reads allocate nothing. */
    private static final class FakeKey extends KeyBinding {
        int clicks;
        boolean down;

        FakeKey(String name, int code) {
            super(name, code, LegacyKeys.CATEGORY);
        }

        @Override
        public boolean wasPressed() {
            if (clicks == 0) {
                return false;
            }
            clicks--;
            return true;
        }

        @Override
        public boolean isPressed() {
            return down;
        }
    }

    private static FakeKey[] fakes(HengstCore core) {
        FakeKey[] maps = new FakeKey[core.keySpecs().size()];
        for (int i = 0; i < maps.length; i++) {
            maps[i] = new FakeKey(core.keySpecs().get(i).translationKey(), 200 + 50 + i);
        }
        return maps;
    }

    /** Another screen of the game (chat, inventory): the core sees a screen that is not its own. */
    private static final UiScreen OTHER_SCREEN = new UiScreen() {
        @Override public void render(Canvas canvas, int mouseX, int mouseY, float partialTick) { }
        @Override public boolean mouseClicked(int mouseX, int mouseY, int button) { return false; }
        @Override public boolean mouseReleased(int mouseX, int mouseY, int button) { return false; }
        @Override public boolean mouseDragged(int mouseX, int mouseY, int button) { return false; }
        @Override public boolean mouseScrolled(int mouseX, int mouseY, double amount) { return false; }
        @Override public boolean keyPressed(UiKey key, boolean shift, boolean control) { return false; }
        @Override public void closed() { }
    };

    private static HengstCore startWithKeys(Path dir, UiScreen[] opened, KeyFeature f) {
        HengstCore core = HengstCore.start(workingPlatform(dir, opened), TimeSource.SYSTEM);
        core.activeProfile().module("keys").setEnabled(true);
        core.registerForTest(f);
        return core;
    }

    /** One binding per key of the core, each on its own key code, in the mod's category. */
    private static KeyBinding[] mappings(HengstCore core) {
        KeyBinding[] maps = new KeyBinding[core.keySpecs().size()];
        for (int i = 0; i < maps.length; i++) {
            maps[i] = new KeyBinding(core.keySpecs().get(i).translationKey(), 200 + i, LegacyKeys.CATEGORY);
        }
        return maps;
    }

    /** What the tick's keyboard loop does for a press without a screen. */
    private static void press(KeyBinding m) {
        KeyBinding.setKeyPressed(m.getCode(), true);
        KeyBinding.onKeyPressed(m.getCode());
    }

    private static void release(KeyBinding m) {
        KeyBinding.setKeyPressed(m.getCode(), false);
    }

    private static final Canvas CANVAS = new Canvas() {
        @Override public int width() { return 320; }
        @Override public int height() { return 240; }
        @Override public int fontHeight() { return 9; }
        @Override public int textWidth(String text) { return 6 * text.length(); }
        @Override public void fill(int x1, int y1, int x2, int y2, int argb) { }
        @Override public void text(String text, int x, int y, int argb, boolean shadow) { }
        @Override public void pushTransform(float translateX, float translateY, float scale) { }
        @Override public void popTransform() { }
    };

    /** A platform that works: a world, an open screen is kept in {@code opened[0]}, a temporary config directory. */
    private static Platform workingPlatform(Path dir, UiScreen[] opened) {
        GameView view = new GameView() {
            @Override public boolean inWorld() { return true; }
            @Override public double playerX() { return 0; }
            @Override public double playerY() { return 0; }
            @Override public double playerZ() { return 0; }
            @Override public float playerYaw() { return 0; }
            @Override public boolean hudHidden() { return false; }
            @Override public boolean debugOverlayOpen() { return false; }
            @Override public boolean screenOpen() { return opened[0] != null; }
            @Override public String serverAddress() { return null; }
            @Override public int pingMillis() { return -1; }
            @Override public Object worldIdentity() { return null; }
            @Override public boolean reducedDebugInfo() { return false; }
        };
        return new Platform() {
            @Override public GameVersion version() { return GameVersion.V1_8_9; }
            @Override public GameView game() { return view; }
            @Override public InputView input() { return null; }
            @Override public Path configDir() { return dir; }
            @Override public String languageCode() { return "en_us"; }
            @Override public void logWarning(String message) { }
            @Override public void openScreen(UiScreen screen) { opened[0] = screen; }
            @Override public void closeScreen() { opened[0] = null; }
        };
    }
}
