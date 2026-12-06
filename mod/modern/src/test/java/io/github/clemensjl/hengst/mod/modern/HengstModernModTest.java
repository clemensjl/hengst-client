package io.github.clemensjl.hengst.mod.modern;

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
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import io.github.clemensjl.hengst.mod.common.platform.InputView;
import io.github.clemensjl.hengst.mod.common.platform.Platform;
import io.github.clemensjl.hengst.mod.common.platform.TimeSource;
import io.github.clemensjl.hengst.mod.common.platform.UiKey;
import io.github.clemensjl.hengst.mod.common.platform.UiScreen;
import io.github.clemensjl.hengst.mod.common.HengstCore;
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
import net.fabricmc.fabric.api.client.rendering.v1.hud.HudElement;
import net.minecraft.client.CameraType;
import net.minecraft.client.KeyMapping;
import net.minecraft.world.phys.Vec3;
import org.junit.jupiter.api.AfterEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** What belongs to the adapter itself; start and failure handling of the guard are tested in common. */
class HengstModernModTest {
    @AfterEach
    void reset() {
        HengstModernMod.ENABLED = false;
    }

    @Test
    void aRuntimeExceptionInAHookKeepsTheModRunning() {
        HengstModernMod.ENABLED = true;
        // No core in the unit test: the hook bodies fail with a NullPointerException, which the guard absorbs.
        assertDoesNotThrow(HengstModernMod::onFrame);
        assertDoesNotThrow(HengstModernMod::onFrame);
        assertTrue(HengstModernMod.ENABLED);
    }

    @Test
    void aHookRegistrationThatFailsLeavesTheModInert() {
        // A renamed or missing API member surfaces as a LinkageError while the listeners are registered.
        assertFalse(HengstModernMod.registerHooks(() -> {
            throw new NoSuchMethodError("renamed API member");
        }));
        assertFalse(HengstModernMod.registerHooks(() -> {
            throw new IllegalStateException("registry closed");
        }));
        assertFalse(HengstModernMod.ENABLED);
        int[] ran = new int[1];
        assertTrue(HengstModernMod.registerHooks(() -> ran[0]++));
        assertEquals(1, ran[0]);
    }

    @Test
    void hooksNeverThrowIntoTheGame() {
        // No core (start failed or not started): the hook bodies catch what the missing core causes.
        assertDoesNotThrow(HengstModernMod::onFrame);
        assertDoesNotThrow(() -> HengstModernMod.onMouseButton(0, true));
    }

    @Test
    void stopWritesPendingChangesEvenAfterAHookFailureSwitchedTheModOff(@TempDir Path dir) throws Exception {
        UiScreen[] opened = new UiScreen[1];
        HengstCore core = HengstModernMod.GUARD.start(() -> workingPlatform(dir, opened), TimeSource.SYSTEM);
        core.onOpenSettingsKey();
        opened[0].render(CANVAS, 0, 0, 0f);
        int[] fps = featureSwitch(opened[0], "fps");
        opened[0].mouseClicked(fps[0], fps[1], 0);                 // the FPS switch: a change waiting to be saved
        Path profile = dir.resolve("hengst/profiles/default.json");
        assertFalse(Files.exists(profile));
        HengstModernMod.ENABLED = true;
        assertTrue(HengstModernMod.GUARD.hookFailed(HengstModernMod.SITE_HUD, new NoSuchMethodError("GuiGraphics.fill")));
        HengstModernMod.ENABLED = false;                                      // what the hook does on true
        HengstModernMod.stopCore(core);
        assertTrue(Files.exists(profile));
    }

    @Test
    void stopWithoutACoreDoesNothing() {
        assertDoesNotThrow(() -> HengstModernMod.stopCore(null));
    }

    @Test
    void aLinkageErrorInAHookDisablesTheMod() {
        HengstModernMod.ENABLED = true;
        HengstModernMod.onHookFailure(HengstModernMod.SITE_FRAME, new NoSuchMethodError("Minecraft.level"));
        assertFalse(HengstModernMod.ENABLED);
    }

    @Test
    void aRuntimeExceptionInAHookDoesNotDisableTheMod() {
        HengstModernMod.ENABLED = true;
        HengstModernMod.onHookFailure(HengstModernMod.SITE_FRAME, new IllegalStateException("test"));
        assertTrue(HengstModernMod.ENABLED);
    }

    @Test
    void theSettingsKeyDoesNothingWhileAnotherScreenIsOpenAndWorksAfterARelease(@TempDir Path dir) {
        UiScreen[] opened = new UiScreen[1];
        HengstCore core = HengstCore.start(workingPlatform(dir, opened), TimeSource.SYSTEM);
        KeyMapping[] maps = mappings(core);
        opened[0] = OTHER_SCREEN;                                  // a game screen such as chat is open
        press(maps[0]);
        ModernKeys.dispatch(core, maps);
        assertSame(OTHER_SCREEN, opened[0]);
        release(maps[0]);
        ModernKeys.dispatch(core, maps);
        opened[0] = null;                                          // the screen closed
        ModernKeys.dispatch(core, maps);
        assertNull(opened[0], "the press with the screen open does not fire later");
        press(maps[0]);
        ModernKeys.dispatch(core, maps);
        assertNotNull(opened[0]);
        assertNotSame(OTHER_SCREEN, opened[0]);
    }

    @Test
    void dispatchReportsChangesOnlyAndAHeldKeyOnce(@TempDir Path dir) {
        KeyFeature f = new KeyFeature();
        HengstCore core = startWithKeys(dir, new UiScreen[1], f);
        KeyMapping[] maps = mappings(core);
        KeyMapping hold = maps[maps.length - 2];
        press(hold);
        ModernKeys.dispatch(core, maps);
        ModernKeys.dispatch(core, maps);                           // still down, no click: nothing
        KeyMapping.click(hold.getDefaultKey());                    // a key repeat while held
        ModernKeys.dispatch(core, maps);
        assertEquals(Arrays.asList("0 down"), f.events);
        release(hold);
        ModernKeys.dispatch(core, maps);
        ModernKeys.dispatch(core, maps);
        assertEquals(Arrays.asList("0 down", "0 up"), f.events);
    }

    @Test
    void aTapWithinOneTickIsAPressAndARelease(@TempDir Path dir) {
        KeyFeature f = new KeyFeature();
        HengstCore core = startWithKeys(dir, new UiScreen[1], f);
        KeyMapping[] maps = mappings(core);
        KeyMapping hold = maps[maps.length - 2];
        press(hold);
        release(hold);
        ModernKeys.dispatch(core, maps);
        assertEquals(Arrays.asList("0 down", "0 up"), f.events);
    }

    @Test
    void aPressKeyWithAScreenOpenDoesNothing(@TempDir Path dir) {
        KeyFeature f = new KeyFeature();
        UiScreen[] opened = new UiScreen[1];
        HengstCore core = startWithKeys(dir, opened, f);
        KeyMapping[] maps = mappings(core);
        core.onOpenSettingsKey();                                  // a screen is open (as with chat)
        assertNotNull(opened[0]);
        press(maps[maps.length - 1]);
        ModernKeys.dispatch(core, maps);
        assertTrue(f.events.isEmpty());
    }

    @Test
    void losingTheWindowFocusReleasesAHeldHoldKey(@TempDir Path dir) {
        KeyFeature f = new KeyFeature();
        HengstCore core = startWithKeys(dir, new UiScreen[1], f);
        KeyMapping[] maps = mappings(core);
        KeyMapping hold = maps[maps.length - 2];
        ModernKeys.focus(core, maps, true);
        press(hold);
        ModernKeys.dispatch(core, maps);
        ModernKeys.focus(core, maps, false);
        assertEquals(Arrays.asList("0 down", "0 up"), f.events);
        ModernKeys.focus(core, maps, false);
        ModernKeys.dispatch(core, maps);                           // the mapping still reads down: no new press
        ModernKeys.focus(core, maps, true);
        ModernKeys.dispatch(core, maps);
        assertEquals(Arrays.asList("0 down", "0 up"), f.events);
        release(hold);
        ModernKeys.dispatch(core, maps);
        press(hold);
        ModernKeys.dispatch(core, maps);
        assertEquals(Arrays.asList("0 down", "0 up", "0 down"), f.events);
    }

    @Test
    void aFocusLossReleaseComesAfterAPressOfTheSameTick(@TempDir Path dir) {
        KeyFeature f = new KeyFeature();
        HengstCore core = startWithKeys(dir, new UiScreen[1], f);
        FakeKey[] maps = fakes(core);
        FakeKey hold = maps[maps.length - 2];
        ModernKeys.tick(core, maps, true);
        hold.clicks = 1;                                           // pressed in the tick the window loses focus
        hold.down = true;
        ModernKeys.tick(core, maps, false);
        assertEquals(Arrays.asList("0 down", "0 up"), f.events);
        ModernKeys.tick(core, maps, false);                            // still reads down: the forced release is final
        ModernKeys.tick(core, maps, true);
        assertEquals(Arrays.asList("0 down", "0 up"), f.events);
    }

    @Test
    void aThrowingFeatureInTheKeyCatalogLeavesTheModInert() {
        KeyMapping[] before = ModernKeys.mappings();
        boolean[] platformCreated = new boolean[1];
        HengstCore core = assertDoesNotThrow(() -> HengstModernMod.start(() -> new ThrowingFeature().keys(), ModernKeys::code,
                () -> {
                    platformCreated[0] = true;
                    return null;
                }));
        assertNull(core);
        assertFalse(platformCreated[0], "the core is not started");
        assertSame(before, ModernKeys.mappings(), "no binding array assigned");
    }

    @Test
    void anUnmappedDefaultKeyLeavesTheModInert() {
        KeyMapping[] before = ModernKeys.mappings();
        boolean[] platformCreated = new boolean[1];
        List<KeyMapping> registered = new ArrayList<>();
        HengstCore core = assertDoesNotThrow(() -> HengstModernMod.start(() -> FeatureCatalog.keys(ModernPlatform.gameVersion()), key -> {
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
        assertSame(before, ModernKeys.mappings(), "no binding array assigned");
    }

    @Test
    void aHelperThatThrowsAfterTheFirstMappingAssignsNoBindingsAndLeavesTheModInert() {
        KeyMapping[] before = ModernKeys.mappings();
        boolean[] platformCreated = new boolean[1];
        List<KeyMapping> registered = new ArrayList<>();
        HengstCore core = assertDoesNotThrow(() -> HengstModernMod.start(() -> FeatureCatalog.keys(ModernPlatform.gameVersion()),
                ModernKeys::code, m -> {
                    if (!registered.isEmpty()) {
                        // What the API mod's helper throws for a duplicate name.
                        throw new IllegalArgumentException("Attempted to register two key bindings with equal ID: " + m.getName());
                    }
                    registered.add(m);
                    return m;
                }, () -> {
                    platformCreated[0] = true;
                    return null;
                }));
        assertNull(core);
        assertEquals(1, registered.size(), "the first mapping went through the helper");
        assertFalse(platformCreated[0], "the core is not started");
        assertSame(before, ModernKeys.mappings(), "no binding array assigned after a partial registration");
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
        long before = mx.getCurrentThreadAllocatedBytes();
        for (int i = 0; i < 1000; i++) {
            tapAndTick(core, maps, i);
        }
        long allocated = mx.getCurrentThreadAllocatedBytes() - before;
        assertEquals(2000, f.downs, "a press of the HOLD and the PRESS key every tick");
        assertEquals(1000, f.ups, "a release of the HOLD key every tick");
        assertTrue(allocated < 2048, "allocated " + allocated + " bytes");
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
        long before = mx.getCurrentThreadAllocatedBytes();
        for (int i = 0; i < 1000; i++) {
            releasedByFocus += heldThroughFocusLoss(core, maps, hold, f);
        }
        long allocated = mx.getCurrentThreadAllocatedBytes() - before;
        assertEquals(1000, f.downs, "a press of the held HOLD key per cycle");
        assertEquals(1000, releasedByFocus, "its release, sent by the focus loss while the key still reads down");
        assertEquals(1000, f.ups, "no second release when the key then reads up");
        assertTrue(allocated < 2048, "allocated " + allocated + " bytes");
    }

    /**
     * The HOLD key pressed and held, the focus lost while it still reads down, then the key released; returns the
     * releases the focus-loss tick delivered.
     */
    private static int heldThroughFocusLoss(HengstCore core, FakeKey[] maps, FakeKey hold, KeyFeature f) {
        hold.clicks = 1;
        hold.down = true;
        ModernKeys.tick(core, maps, true);
        int ups = f.ups;
        ModernKeys.tick(core, maps, false);
        int released = f.ups - ups;
        hold.down = false;
        ModernKeys.tick(core, maps, true);
        return released;
    }

    /** A click on the HOLD and the PRESS key, released in the same tick; the focus is lost every second tick. */
    private static void tapAndTick(HengstCore core, FakeKey[] maps, int i) {
        maps[maps.length - 2].clicks = 1;
        maps[maps.length - 1].clicks = 1;
        ModernKeys.tick(core, maps, (i & 1) == 0);
    }

    @Test
    void key_dispatch_allocates_nothing(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1]), TimeSource.SYSTEM);
        KeyMapping[] maps = mappings(core);
        for (int i = 0; i < 2000; i++) {
            ModernKeys.dispatch(core, maps);                       // warm up
        }
        com.sun.management.ThreadMXBean mx = (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
        long before = mx.getCurrentThreadAllocatedBytes();
        for (int i = 0; i < 2000; i++) {
            ModernKeys.dispatch(core, maps);
        }
        long allocated = mx.getCurrentThreadAllocatedBytes() - before;
        assertTrue(allocated < 2048, "allocated " + allocated + " bytes");   // an iterator per call: over 60 KB
    }

    @Test
    void vanilla_effects_drawn_when_feature_off(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        try {
            HengstModernMod.ENABLED = true;
            assertTrue(HengstModernMod.drawVanillaEffects(core), "module off");
            core.activeProfile().module("potion_effects").setEnabled(true);
            core.applyConfigForTest();
            assertFalse(HengstModernMod.drawVanillaEffects(core), "module on, hide_vanilla on by default");
            HengstModernMod.ENABLED = false;
            assertTrue(HengstModernMod.drawVanillaEffects(core), "mod inactive");
            assertTrue(HengstModernMod.drawVanillaEffects(null), "no core");
        } finally {
            core.activeProfile().module("potion_effects").setEnabled(false);
            core.applyConfigForTest();
        }
        HengstModernMod.ENABLED = true;
        assertTrue(HengstModernMod.drawVanillaEffects(core), "module switched off again");
    }

    @Test
    void the_effects_hook_allocates_nothing(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        try {
            HengstModernMod.ENABLED = true;
            core.activeProfile().module("potion_effects").setEnabled(true);
            core.applyConfigForTest();
            for (int i = 0; i < 2000; i++) {
                HengstModernMod.drawVanillaEffects(core);          // warm up
            }
            com.sun.management.ThreadMXBean mx = (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
            long before = mx.getCurrentThreadAllocatedBytes();
            for (int i = 0; i < 2000; i++) {
                HengstModernMod.drawVanillaEffects(core);
            }
            long allocated = mx.getCurrentThreadAllocatedBytes() - before;
            assertEquals(0, allocated, "allocated " + allocated + " bytes");
        } finally {
            core.activeProfile().module("potion_effects").setEnabled(false);
            core.applyConfigForTest();
        }
    }

    @Test
    void replaced_elements_delegate_to_vanilla_when_off(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        int[] calls = new int[1];
        HudElement vanilla = (graphics, delta) -> calls[0]++;
        HengstModernMod.ENABLED = true;
        // Off: the game's element runs as it is (no graphics needed, nothing is transformed).
        ModernTweaks.drawScoreboard(core, vanilla, null, null);
        ModernTweaks.drawBossBar(core, vanilla, null, null);
        assertEquals(2, calls[0], "both tweaks off");
        ModernTweaks.drawScoreboard(null, vanilla, null, null);
        ModernTweaks.drawBossBar(null, vanilla, null, null);
        assertEquals(4, calls[0], "no core");
        try {
            enable(core, "scoreboard");
            enable(core, "boss_bar");
            HengstModernMod.ENABLED = false;
            ModernTweaks.drawScoreboard(core, vanilla, null, null);
            ModernTweaks.drawBossBar(core, vanilla, null, null);
            assertEquals(6, calls[0], "mod inactive");
            HengstModernMod.ENABLED = true;
            core.activeProfile().module("boss_bar").setOption("hidden", true);
            core.applyConfigForTest();
            ModernTweaks.drawBossBar(core, vanilla, null, null);
            assertEquals(6, calls[0], "hidden boss bar: the game's element is skipped");
        } finally {
            disable(core, "scoreboard");
            disable(core, "boss_bar");
        }
        ModernTweaks.drawBossBar(core, vanilla, null, null);
        assertEquals(7, calls[0], "switched off again");
    }

    @Test
    void tweak_hooks_answer_with_the_game_when_off(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        for (boolean enabled : new boolean[] {true, false}) {
            HengstModernMod.ENABLED = enabled;
            for (HengstCore c : new HengstCore[] {core, null}) {
                assertEquals(0x4C000000, ModernTweaks.scoreboardBackground(c, 0x4C000000));
                assertTrue(ModernTweaks.drawScoreText(c));
                assertTrue(ModernTweaks.drawCameraOverlay(c, ModernTweaks.PUMPKIN_OVERLAY));
                assertTrue(ModernTweaks.drawFire(c));
                assertEquals(0f, ModernTweaks.fireOffset(c));
                assertEquals(0f, ModernTweaks.shieldOffset(c, null));
                assertEquals(13, ModernTweaks.pingColumn(c, 13));
                assertFalse(ModernTweaks.drawPingNumber(c, null, 80, 0, 0, 42), "ping icon drawn");
                assertTrue(ModernTweaks.drawVanillaCrosshair(c, null, ModernTweaks.CROSSHAIR_SPRITE));
                assertDoesNotThrow(() -> ModernTweaks.saturation(c, null));
            }
        }
    }

    @Test
    void active_tweaks_answer_from_their_options(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        HengstModernMod.ENABLED = true;
        try {
            enable(core, "scoreboard");
            core.activeProfile().module("scoreboard").setOption("background", 60);
            core.activeProfile().module("scoreboard").setOption("hide_numbers", true);
            enable(core, "overlays");
            core.applyConfigForTest();
            assertEquals(0x98000000, ModernTweaks.scoreboardBackground(core, 0x4C000000), "alpha doubled");
            assertFalse(ModernTweaks.drawScoreText(core));
            assertFalse(ModernTweaks.drawCameraOverlay(core, ModernTweaks.PUMPKIN_OVERLAY), "pumpkin_hidden default on");
            assertTrue(ModernTweaks.drawCameraOverlay(core,
                    net.minecraft.resources.Identifier.withDefaultNamespace("textures/misc/powder_snow_outline.png")));
            assertEquals(0.1f, ModernTweaks.fireOffset(core), 1e-6f);
            core.activeProfile().module("overlays").setOption("fire_offset", 0.2);
            core.applyConfigForTest();
            assertEquals(0.15f, ModernTweaks.fireOffset(core), 1e-6f, "a stored 0.2 is limited to the maximum 0.15");
            assertTrue(ModernTweaks.drawVanillaCrosshair(core, null,
                    net.minecraft.resources.Identifier.withDefaultNamespace("hud/crosshair_attack_indicator_full")),
                    "only the crosshair sprite is the tweak's");
        } finally {
            disable(core, "scoreboard");
            disable(core, "overlays");
        }
    }

    @Test
    void tweak_hooks_allocate_nothing(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        HengstModernMod.ENABLED = true;
        try {
            for (int round = 0; round < 2; round++) {                // off, then on
                // Warm up long enough for the JIT to settle after the switch-on: with 2000 calls round 1 saw a one-off
                // 2.3 KB depending on which tests ran before (no allocation per call: that would be over 30 KB).
                for (int i = 0; i < 20000; i++) {
                    tweakQueries(core);
                }
                com.sun.management.ThreadMXBean mx =
                        (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
                long before = mx.getCurrentThreadAllocatedBytes();
                for (int i = 0; i < 2000; i++) {
                    tweakQueries(core);
                }
                long allocated = mx.getCurrentThreadAllocatedBytes() - before;
                // JIT noise as in the tests above; one allocation per call would be over 30 KB.
                assertTrue(allocated < 2048, "round " + round + ": allocated " + allocated + " bytes");
                enable(core, "scoreboard");
                enable(core, "overlays");
            }
        } finally {
            disable(core, "scoreboard");
            disable(core, "overlays");
        }
    }

    private static int sink;

    private static void tweakQueries(HengstCore core) {
        sink += ModernTweaks.scoreboardBackground(core, 0x4C000000);
        sink += ModernTweaks.drawScoreText(core) ? 1 : 0;
        sink += ModernTweaks.drawCameraOverlay(core, ModernTweaks.PUMPKIN_OVERLAY) ? 1 : 0;
        sink += (int) ModernTweaks.fireOffset(core);
    }

    // ----- M3: ModernCombat -----

    @Test
    void attacks_count_only_on_the_client_side_while_the_combo_runs(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        io.github.clemensjl.hengst.mod.common.hud.modules.ComboModule combo =
                (io.github.clemensjl.hengst.mod.common.hud.modules.ComboModule) core.registry().byId("combo");
        HengstModernMod.ENABLED = true;
        try {
            ModernCombat.attack(core, true, 7);
            core.onClientTick();
            assertEquals("", combo.text(), "combo off: nothing counted");
            enable(core, "combo");
            ModernCombat.attack(core, true, 7);
            ModernCombat.attack(core, false, 7); // the integrated server's call for the same hit
            ModernCombat.attack(core, true, 7);
            ModernCombat.attack(null, true, 7);
            core.onClientTick();
            assertEquals("Combo: 2", combo.text());
            HengstModernMod.ENABLED = false;
            ModernCombat.attack(core, true, 7);
            HengstModernMod.ENABLED = true;
            core.onClientTick();
            assertEquals("Combo: 2", combo.text(), "the mod switched off counts nothing");
        } finally {
            disable(core, "combo");
        }
    }

    @Test
    void toggled_keys_are_held_and_released_once(@TempDir Path dir) {
        UiScreen[] opened = new UiScreen[1];
        HengstCore core = HengstCore.start(workingPlatform(dir, opened, ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        FakeKey sprint = new FakeKey("key.test.sprint", 1);
        FakeKey sneak = new FakeKey("key.test.sneak", 2);
        List<String> writes = new ArrayList<>();
        ModernCombat.DownWriter writer = (m, down) -> writes.add(m.getName() + "=" + down);
        HengstModernMod.ENABLED = true;
        try {
            ModernCombat.keys(core, sprint, sneak, writer);
            assertTrue(writes.isEmpty(), "feature off: the keys are not touched");
            enable(core, "toggle_sprint");
            int index = core.keySpecs().indexOf(core.keySpecs().stream()
                    .filter(k -> k.id().equals("toggle_sprint.sprint")).findFirst().get());
            core.onFeatureKey(index, true);
            core.onFeatureKey(index, false);
            ModernCombat.keys(core, sprint, sneak, writer);
            ModernCombat.keys(core, sprint, sneak, writer);
            assertEquals(Arrays.asList("key.test.sprint=true", "key.test.sprint=true"), writes, "held every tick");
            writes.clear();
            opened[0] = OTHER_SCREEN;
            ModernCombat.keys(core, sprint, sneak, writer);
            ModernCombat.keys(core, sprint, sneak, writer);
            assertEquals(Arrays.asList("key.test.sprint=false"), writes, "a screen releases it once");
            writes.clear();
            opened[0] = null;
            ModernCombat.keys(core, sprint, sneak, writer);
            disable(core, "toggle_sprint");
            ModernCombat.keys(core, sprint, sneak, writer);
            ModernCombat.keys(core, sprint, sneak, writer);
            assertEquals(Arrays.asList("key.test.sprint=true", "key.test.sprint=false"), writes,
                    "switched off: released once, then left alone");
        } finally {
            disable(core, "toggle_sprint");
        }
    }

    @Test
    void the_hit_texel_is_the_game_one_unless_the_tweak_runs(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        for (boolean enabled : new boolean[] {true, false}) {
            HengstModernMod.ENABLED = enabled;
            assertEquals(0xB2FF0000, ModernCombat.hitTexel(core));
            assertEquals(0xB2FF0000, ModernCombat.hitTexel(null));
        }
        HengstModernMod.ENABLED = true;
        try {
            enable(core, "hit_color");
            assertEquals(0xB2FF0000, ModernCombat.hitTexel(core), "defaults: the game's colour");
            core.activeProfile().module("hit_color").setOption("colour", "blue");
            core.activeProfile().module("hit_color").setOption("opacity", 50);
            core.applyConfigForTest();
            assertEquals(0x7F0000FF, ModernCombat.hitTexel(core));
        } finally {
            disable(core, "hit_color");
        }
        assertEquals(0xB2FF0000, ModernCombat.hitTexel(core), "off again: the game's colour");
    }

    @Test
    void the_m3_hooks_allocate_nothing(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        FakeKey sprint = new FakeKey("key.test.sprint2", 3);
        FakeKey sneak = new FakeKey("key.test.sneak2", 4);
        ModernCombat.DownWriter writer = (m, down) -> sink += down ? 1 : 0;
        HengstModernMod.ENABLED = true;
        try {
            enable(core, "combo");
            enable(core, "toggle_sprint");
            enable(core, "hit_color");
            core.activeProfile().module("toggle_sprint").setOption("always_sprint", true);
            core.applyConfigForTest();
            for (int i = 0; i < 3000; i++) {
                ModernCombat.attack(core, true, 3);
                ModernCombat.keys(core, sprint, sneak, writer);
                sink += ModernCombat.hitTexel(core);
            }
            com.sun.management.ThreadMXBean mx =
                    (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
            long before = mx.getCurrentThreadAllocatedBytes();
            for (int i = 0; i < 3000; i++) {
                ModernCombat.attack(core, true, 3);
                ModernCombat.keys(core, sprint, sneak, writer);
                sink += ModernCombat.hitTexel(core);
            }
            long allocated = mx.getCurrentThreadAllocatedBytes() - before;
            assertTrue(allocated < 2048, "allocated " + allocated + " bytes");
        } finally {
            disable(core, "combo");
            disable(core, "toggle_sprint");
            disable(core, "hit_color");
            ModernCombat.keys(core, sprint, sneak, writer); // releases the forced key: no state left for other tests
        }
    }

    private static int keyOf(HengstCore core, String id) {
        for (int i = 0; i < core.keySpecs().size(); i++) {
            if (core.keySpecs().get(i).id().equals(id)) return i;
        }
        throw new AssertionError(id);
    }

    @Test
    void zoom_and_static_fov_answer_the_game_unless_their_tweak_runs(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        HengstModernMod.ENABLED = true;
        try {
            assertEquals(70f, ModernCamera.worldFov(core, 70f));
            assertEquals(70f, ModernCamera.worldFov(null, 70f));
            assertEquals(1.0, ModernCamera.mouseScale(core));
            assertEquals(1.1f, ModernCamera.fovModifier(core, 1.1f, false));
            enable(core, "zoom");
            enable(core, "static_fov");
            core.onFeatureKey(keyOf(core, "zoom.hold"), true);
            assertEquals(17.5f, ModernCamera.worldFov(core, 70f), 1e-4f);
            assertEquals(0.25, ModernCamera.mouseScale(core), 1e-9);
            assertEquals(1.0f, ModernCamera.fovModifier(core, 1.1f, false));
            assertEquals(0.1f, ModernCamera.fovModifier(core, 0.1f, true), "the spyglass keeps its zoom");
            HengstModernMod.ENABLED = false;
            assertEquals(70f, ModernCamera.worldFov(core, 70f), "mod off: the game's values");
            assertEquals(1.1f, ModernCamera.fovModifier(core, 1.1f, false));
            HengstModernMod.ENABLED = true;
            core.onFeatureKey(keyOf(core, "zoom.hold"), false);
            assertEquals(70f, ModernCamera.worldFov(core, 70f));
        } finally {
            disable(core, "zoom");
            disable(core, "static_fov");
        }
    }

    @Test
    void freelook_takes_the_mouse_and_the_camera_while_held(@TempDir Path dir) {
        Platform platform = workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion());
        HengstCore core = HengstCore.start(platform, TimeSource.SYSTEM);
        List<String> turns = new ArrayList<>();
        ModernCamera.Turn sink = (dx, dy) -> turns.add(dx + "," + dy);
        HengstModernMod.ENABLED = true;
        try {
            ModernCamera.turn(core, 10, 20, sink);
            assertEquals(Arrays.asList("10.0,20.0"), turns, "off: the player turns as usual");
            assertEquals(33f, ModernCamera.cameraYaw(core, true, 33f));
            enable(core, "freelook");
            core.onFeatureKey(keyOf(core, "freelook.hold"), true);
            core.freelookTweak().tick(platform.game());
            turns.clear();
            ModernCamera.turn(core, 100, -40, sink);
            assertTrue(turns.isEmpty(), "held: the player does not turn");
            assertEquals(15f, ModernCamera.cameraYaw(core, true, 33f), 1e-4f, "0 + 100 * 0.15");
            assertEquals(-6f, ModernCamera.cameraPitch(core, true, 5f), 1e-4f, "0 - 40 * 0.15");
            assertEquals(33f, ModernCamera.cameraYaw(core, false, 33f), "another camera entity: the game's");
            assertTrue(ModernCamera.thirdPerson(core));
            core.onFeatureKey(keyOf(core, "freelook.hold"), false);
            ModernCamera.turn(core, 1, 2, sink);
            assertEquals(Arrays.asList("1.0,2.0"), turns);
            assertEquals(33f, ModernCamera.cameraYaw(core, true, 33f));
            assertFalse(ModernCamera.thirdPerson(core));
        } finally {
            disable(core, "freelook");
        }
    }

    @Test
    void zoom_slows_the_turn_the_player_gets(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        List<String> turns = new ArrayList<>();
        HengstModernMod.ENABLED = true;
        try {
            enable(core, "zoom");
            core.onFeatureKey(keyOf(core, "zoom.hold"), true);
            ModernCamera.turn(core, 8, -4, (dx, dy) -> turns.add(dx + "," + dy));
            assertEquals(Arrays.asList("2.0,-1.0"), turns);
            core.onFeatureKey(keyOf(core, "zoom.hold"), false);
        } finally {
            disable(core, "zoom");
        }
    }

    @Test
    void the_perspective_is_switched_only_while_freelook_wants_it_and_given_back() {
        ModernCamera.PerspectiveHold hold = new ModernCamera.PerspectiveHold();
        assertNull(hold.apply(false, CameraType.FIRST_PERSON), "never wanted: untouched");
        assertEquals(CameraType.THIRD_PERSON_BACK, hold.apply(true, CameraType.FIRST_PERSON));
        assertNull(hold.apply(true, CameraType.THIRD_PERSON_BACK), "held: nothing to do");
        assertEquals(CameraType.FIRST_PERSON, hold.apply(false, CameraType.THIRD_PERSON_BACK), "given back");
        assertNull(hold.apply(false, CameraType.FIRST_PERSON));
        assertNull(hold.apply(true, CameraType.THIRD_PERSON_FRONT), "already third person: left alone");
        assertNull(hold.apply(false, CameraType.THIRD_PERSON_FRONT), "and nothing to give back");
        assertEquals(CameraType.THIRD_PERSON_BACK, hold.apply(true, CameraType.FIRST_PERSON));
        assertNull(hold.apply(false, CameraType.THIRD_PERSON_FRONT), "the player changed it meanwhile: theirs wins");
    }

    @Test
    void hitbox_answers_are_the_games_unless_the_tweak_runs(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        HengstModernMod.ENABLED = true;
        try {
            assertTrue(ModernCamera.hitboxShown(core, 0));
            assertEquals(-1, ModernCamera.hitboxColor(core, -1));
            assertTrue(ModernCamera.eyeHeightShown(core));
            assertTrue(ModernCamera.lookLineShown(core));
            enable(core, "hitboxes");
            core.activeProfile().module("hitboxes").setOption("colour", "red");
            core.activeProfile().module("hitboxes").setOption("mobs", false);
            core.activeProfile().module("hitboxes").setOption("eye_height", false);
            core.activeProfile().module("hitboxes").setOption("look_line", false);
            core.applyConfigForTest();
            assertEquals(0xFFFF0000, ModernCamera.hitboxColor(core, -1));
            assertFalse(ModernCamera.hitboxShown(core, 1));
            assertTrue(ModernCamera.hitboxShown(core, 0));
            assertFalse(ModernCamera.eyeHeightShown(core));
            assertFalse(ModernCamera.lookLineShown(core));
        } finally {
            disable(core, "hitboxes");
        }
        assertEquals(-1, ModernCamera.hitboxColor(core, -1));
    }

    @Test
    void reach_is_measured_from_the_eyes_on_the_client_only(@TempDir Path dir) {
        Platform platform = workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion());
        HengstCore core = HengstCore.start(platform, TimeSource.SYSTEM);
        HengstModernMod.ENABLED = true;
        try {
            ModernCombat.reach(core, true, new Vec3(0, 1.62, 0), new Vec3(1, 1.62, 0));
            assertEquals(-1.0, ModernCombat.lastReachForTest(), "off: nothing is measured");
            enable(core, "reach");
            ModernCombat.reach(core, false, new Vec3(0, 1.62, 0), new Vec3(3, 1.62, 0));
            assertEquals(-1.0, ModernCombat.lastReachForTest(), "the integrated server's call does not count");
            ModernCombat.reach(core, true, new Vec3(0, 1.62, 0), null);
            assertEquals(-1.0, ModernCombat.lastReachForTest(), "no hit location: nothing is measured");
            ModernCombat.reach(core, true, new Vec3(0, 1.62, 0), new Vec3(3, 1.62, 4));
            assertEquals(5.0, ModernCombat.lastReachForTest(), 1e-9);
        } finally {
            disable(core, "reach");
        }
    }

    @Test
    void the_m4_hooks_allocate_nothing(@TempDir Path dir) {
        Platform platform = workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion());
        HengstCore core = HengstCore.start(platform, TimeSource.SYSTEM);
        HengstModernMod.ENABLED = true;
        ModernCamera.Turn turn = (dx, dy) -> sink += dx;
        Vec3 eye = new Vec3(0, 1.62, 0);
        Vec3 hit = new Vec3(2, 1.62, 0);
        try {
            for (String id : new String[] {"zoom", "freelook", "hitboxes", "static_fov", "reach"}) enable(core, id);
            core.onFeatureKey(keyOf(core, "zoom.hold"), true);
            core.onFeatureKey(keyOf(core, "freelook.hold"), true);
            core.freelookTweak().tick(platform.game());
            for (int i = 0; i < 20000; i++) sink += m4Frame(core, turn, eye, hit, i);
            com.sun.management.ThreadMXBean mx =
                    (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
            long before = mx.getCurrentThreadAllocatedBytes();
            for (int i = 0; i < 20000; i++) sink += m4Frame(core, turn, eye, hit, i);
            long allocated = mx.getCurrentThreadAllocatedBytes() - before;
            assertTrue(allocated < 2048, "allocated " + allocated + " bytes");
        } finally {
            core.onFeatureKey(keyOf(core, "zoom.hold"), false);
            core.onFeatureKey(keyOf(core, "freelook.hold"), false);
            for (String id : new String[] {"zoom", "freelook", "hitboxes", "static_fov", "reach"}) disable(core, id);
        }
    }

    private static float m4Frame(HengstCore core, ModernCamera.Turn turn, Vec3 eye, Vec3 hit, int i) {
        ModernCamera.turn(core, 0.5, -0.5, turn);
        float f = ModernCamera.worldFov(core, 70f) + ModernCamera.fovModifier(core, 1.1f, false)
                + ModernCamera.cameraYaw(core, true, 1f) + ModernCamera.cameraPitch(core, true, 1f)
                + ModernCamera.hitboxColor(core, -1) + (ModernCamera.eyeHeightShown(core) ? 1 : 0)
                + (ModernCamera.lookLineShown(core) ? 1 : 0) + (ModernCamera.hitboxShown(core, i % 3) ? 1 : 0);
        ModernCombat.reach(core, true, eye, hit);
        return f;
    }

    private static final String[] WORLD = {"fullbright", "block_outline", "item_physics", "particles", "time",
            "weather", "tnt_countdown", "chunk_borders"};

    @Test
    void world_hooks_answer_the_game_unless_their_tweak_runs(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        int[] toggles = new int[1];
        Runnable toggle = () -> toggles[0]++;
        HengstModernMod.ENABLED = true;
        try {
            for (HengstCore c : new HengstCore[] {core, null}) {
                assertEquals(0.2f, ModernWorld.nightVision(c, 0.2f));
                assertEquals(0x66000000, ModernWorld.outlineColor(c, 0x66000000));
                assertEquals(0.5f, ModernWorld.bobSin(c, 0.5f));
                assertEquals(2.5f, ModernWorld.itemSpin(c, 2.5f, 1f));
                assertFalse(ModernWorld.itemFlat(c, false));
                assertEquals(0.3f, ModernWorld.itemHeight(c, 0.3f, false, -0.01, 0.01));
                assertTrue(ModernWorld.keepParticle(c, false));
                assertEquals(1234L, ModernWorld.dayTime(c, 1234L));
                assertEquals(0.4f, ModernWorld.rain(c, 0.4f));
                assertEquals(0.1f, ModernWorld.thunder(c, 0.1f));
                assertNull(ModernWorld.tntLabel(c, 80));
                ModernWorld.chunkBorders(c, false, toggle);
            }
            for (String id : WORLD) enable(core, id);
            core.activeProfile().module("particles").setOption("amount", 0);
            core.activeProfile().module("weather").setOption("weather", "thunder");
            core.applyConfigForTest();
            HengstModernMod.ENABLED = false;
            assertEquals(0.2f, ModernWorld.nightVision(core, 0.2f), "mod off: the game's values");
            assertTrue(ModernWorld.keepParticle(core, false));
            assertNull(ModernWorld.tntLabel(core, 80));
            HengstModernMod.ENABLED = true;
            assertEquals(1f, ModernWorld.nightVision(core, 0.2f));
            assertEquals(0x66ABCDEF, ModernWorld.outlineColor(core, 0xFFABCDEF), "the game's colour at 40 %");
            assertEquals(-1f, ModernWorld.bobSin(core, 0.5f), "the bob's lowest point: on the ground");
            assertEquals(1f, ModernWorld.itemSpin(core, 2.5f, 1f));
            assertTrue(ModernWorld.itemFlat(core, false));
            assertFalse(ModernWorld.itemFlat(core, true), "a block model stands");
            assertEquals(0.3f, ModernWorld.itemHeight(core, 0.3f, true, -0.01, 0.01), "a block keeps the game's");
            assertEquals(ModernWorld.flatHeight(-0.02, 0.03), ModernWorld.itemHeight(core, 0.3f, false, -0.02, 0.03));
            assertFalse(ModernWorld.keepParticle(core, false), "amount 0: none");
            assertTrue(ModernWorld.keepParticle(core, true), "the pickup animation is not an effect");
            assertEquals(6_000L, ModernWorld.dayTime(core, 1234L));
            assertEquals(1f, ModernWorld.rain(core, 0f));
            assertEquals(1f, ModernWorld.thunder(core, 0f));
            assertEquals("4.0", ModernWorld.tntLabel(core, 80).getString());
            assertSame(ModernWorld.tntLabel(core, 80), ModernWorld.tntLabel(core, 80), "one component per value");
            assertEquals("60.0+", ModernWorld.tntLabel(core, 5000).getString());
            assertEquals(0x55FF55, ModernWorld.tntLabel(core, 80).getStyle().getColor().getValue());
            assertEquals(0xFF5555, ModernWorld.tntLabel(core, 3).getStyle().getColor().getValue());
            assertEquals(0, toggles[0], "no press yet");
            int key = keyOf(core, "chunk_borders.toggle");
            core.onFeatureKey(key, true);
            core.onFeatureKey(key, false);
            ModernWorld.chunkBorders(core, true, toggle);
            assertEquals(0, toggles[0], "reduced debug info: refused like F3+G");
            core.onFeatureKey(key, true);
            core.onFeatureKey(key, false);
            ModernWorld.chunkBorders(core, false, toggle);
            ModernWorld.chunkBorders(core, false, toggle);
            assertEquals(1, toggles[0], "once per press");
        } finally {
            for (String id : WORLD) disable(core, id);
        }
    }

    @Test
    void a_flat_item_rests_on_its_thickness() {
        assertEquals(0.04f, ModernWorld.flatHeight(-0.03, 0.03), 1e-6f);
        assertEquals(0.05f, ModernWorld.flatHeight(-0.04, 0.01), 1e-6f, "the larger half after the turn");
        assertEquals(0.01f, ModernWorld.flatHeight(0.0, 0.0), 1e-6f);
    }

    @Test
    void world_hooks_allocate_nothing(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        Runnable toggle = () -> sink++;
        HengstModernMod.ENABLED = true;
        try {
            for (String id : WORLD) enable(core, id);
            for (int i = 0; i < 20_000; i++) worldQueries(core, i, toggle);
            com.sun.management.ThreadMXBean mx =
                    (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
            long before = mx.getCurrentThreadAllocatedBytes();
            for (int i = 0; i < 20_000; i++) worldQueries(core, i, toggle);
            long allocated = mx.getCurrentThreadAllocatedBytes() - before;
            assertTrue(allocated < 2048, "allocated " + allocated + " bytes");
        } finally {
            for (String id : WORLD) disable(core, id);
        }
    }

    private static void worldQueries(HengstCore core, int i, Runnable toggle) {
        float f = ModernWorld.nightVision(core, 0f) + ModernWorld.outlineColor(core, 0x66000000)
                + ModernWorld.bobSin(core, 0.5f) + ModernWorld.itemSpin(core, 1f, 2f)
                + ModernWorld.itemHeight(core, 0.3f, i % 2 == 0, -0.02, 0.02)
                + ModernWorld.dayTime(core, i) + ModernWorld.rain(core, 0f) + ModernWorld.thunder(core, 0f);
        f += ModernWorld.keepParticle(core, false) ? 1 : 0;
        f += ModernWorld.itemFlat(core, false) ? 1 : 0;
        f += ModernWorld.tntLabel(core, i % 81) == null ? 0 : 1;
        ModernWorld.chunkBorders(core, false, toggle);
        sink += (int) f;
    }

    // ----- M7: ModernRender -----

    private static final String[] RENDER = {"motion_blur", "glint_color", "menu_blur"};
    /** Both nodes ship the same resources; each uses the post effects and shader written for its shader syntax. */
    //? if >=26.1 {
    private static final String SHADER_TAG = "26_3";
    //?} else {
    /*private static final String SHADER_TAG = "1_21_11";
    *///?}

    @Test
    void render_hooks_answer_the_game_unless_their_tweak_runs(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        HengstModernMod.ENABLED = true;
        try {
            for (HengstCore c : new HengstCore[] {core, null}) {
                assertNull(ModernRender.motionBlurEffect(c));
                assertEquals(7, ModernRender.menuBlur(c, 7));
                assertEquals(3, ModernRender.guiScale(c, 3));
                //? if <26.1 {
                /*org.joml.Vector4f white = new org.joml.Vector4f(1f, 1f, 1f, 1f);
                assertSame(white, ModernRender.glintModulator(c, white));
                *///?}
            }
            for (String id : RENDER) enable(core, id);
            core.activeProfile().module("motion_blur").setOption("strength", "high");
            core.activeProfile().module("menu_blur").setOption("blur", 0);
            core.activeProfile().module("menu_blur").setOption("gui_scale", "2");
            core.activeProfile().module("glint_color").setOption("colour", "red");
            core.applyConfigForTest();
            HengstModernMod.ENABLED = false;
            assertNull(ModernRender.motionBlurEffect(core), "mod off: no effect");
            assertEquals(7, ModernRender.menuBlur(core, 7));
            assertEquals(3, ModernRender.guiScale(core, 3));
            HengstModernMod.ENABLED = true;
            assertEquals("hengst:motion_blur_" + SHADER_TAG + "_2", ModernRender.motionBlurEffect(core).toString());
            assertSame(ModernRender.motionBlurEffect(core), ModernRender.motionBlurEffect(core), "one id per level");
            assertEquals(0, ModernRender.menuBlur(core, 7));
            assertEquals(2, ModernRender.guiScale(core, 0));
            //? if <26.1 {
            /*org.joml.Vector4f white = new org.joml.Vector4f(1f, 1f, 1f, 1f);
            org.joml.Vector4fc red = ModernRender.glintModulator(core, white);
            assertEquals(0xE0 / 128f, red.x(), 1e-6f);
            assertEquals(0x20 / 64f, red.y(), 1e-6f);
            assertEquals(0x20 / 204f, red.z(), 1e-6f);
            assertEquals(1f, red.w());
            assertEquals(new org.joml.Vector4f(1f, 1f, 1f, 1f), white, "the game's vector stays as it was");
            *///?}
            core.activeProfile().module("motion_blur").setOption("strength", "low");
            core.applyConfigForTest();
            assertEquals("hengst:motion_blur_" + SHADER_TAG + "_0", ModernRender.motionBlurEffect(core).toString());
        } finally {
            for (String id : RENDER) disable(core, id);
        }
    }

    @Test
    void the_gui_scale_is_applied_once_per_change_of_the_mods_value(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        int[] resizes = new int[1];
        Runnable resize = () -> resizes[0]++;
        HengstModernMod.ENABLED = true;
        try {
            ModernRender.guiScaleTick(core, 3, resize);
            ModernRender.guiScaleTick(core, 3, resize);
            int base = resizes[0];
            assertTrue(base <= 1, "at most one resize to settle the state left by other tests");
            enable(core, "menu_blur");
            core.activeProfile().module("menu_blur").setOption("gui_scale", "2");
            core.applyConfigForTest();
            ModernRender.guiScaleTick(core, 3, resize);
            assertEquals(base + 1, resizes[0], "the mod's scale replaces the game's");
            ModernRender.guiScaleTick(core, 3, resize);
            assertEquals(base + 1, resizes[0], "once");
            ModernRender.guiScaleTick(core, 4, resize);
            assertEquals(base + 1, resizes[0], "the game's own change: the game resizes, the mod's value stays");
            disable(core, "menu_blur");
            ModernRender.guiScaleTick(core, 4, resize);
            assertEquals(base + 2, resizes[0], "switched off: back to the game's scale");
            HengstModernMod.ENABLED = false;
            ModernRender.guiScaleTick(core, 5, resize);
            assertEquals(base + 2, resizes[0], "mod off: nothing");
        } finally {
            disable(core, "menu_blur");
        }
    }

    @Test
    void render_hooks_allocate_nothing(@TempDir Path dir) {
        HengstCore core = HengstCore.start(workingPlatform(dir, new UiScreen[1], ModernPlatform.gameVersion()),
                TimeSource.SYSTEM);
        Runnable resize = () -> sink++;
        HengstModernMod.ENABLED = true;
        try {
            for (String id : RENDER) enable(core, id);
            for (int i = 0; i < 20_000; i++) renderQueries(core, i, resize);
            com.sun.management.ThreadMXBean mx =
                    (com.sun.management.ThreadMXBean) ManagementFactory.getThreadMXBean();
            long before = mx.getCurrentThreadAllocatedBytes();
            for (int i = 0; i < 20_000; i++) renderQueries(core, i, resize);
            long allocated = mx.getCurrentThreadAllocatedBytes() - before;
            assertTrue(allocated < 2048, "allocated " + allocated + " bytes");
        } finally {
            for (String id : RENDER) disable(core, id);
        }
    }

    //? if <26.1 {
    /*private static final org.joml.Vector4f WHITE = new org.joml.Vector4f(1f, 1f, 1f, 1f);
    *///?}

    private static void renderQueries(HengstCore core, int i, Runnable resize) {
        sink += ModernRender.motionBlurEffect(core) == null ? 0 : 1;
        sink += ModernRender.menuBlur(core, i % 11) + ModernRender.guiScale(core, i % 7);
        ModernRender.guiScaleTick(core, 2, resize);
        //? if <26.1 {
        /*sink += (int) ModernRender.glintModulator(core, WHITE).x();
        *///?}
    }

    @Test
    void the_motion_blur_effects_ship_for_every_level() throws Exception {
        for (int level = 0; level < io.github.clemensjl.hengst.mod.common.feature.tweaks.MotionBlurTweak.LEVELS;
                level++) {
            String path = "assets/hengst/post_effect/motion_blur_" + SHADER_TAG + "_" + level + ".json";
            String json = resource(path);
            assertTrue(json.contains("\"persistent\": true"), path + ": the last frame survives the frame");
            assertTrue(json.contains("\"hengst:post/motion_blur_" + SHADER_TAG + "\""), path + ": own shader");
            float blend = io.github.clemensjl.hengst.mod.common.feature.tweaks.MotionBlurTweak.blendOf(level);
            assertTrue(json.contains("\"value\": " + blend), path + ": share " + blend);
            assertEquals("hengst:motion_blur_" + SHADER_TAG + "_" + level, ModernRender.effectId(level).toString());
        }
        String shader = resource("assets/hengst/shaders/post/motion_blur_" + SHADER_TAG + ".fsh");
        //? if >=26.1 {
        assertTrue(shader.contains("layout(location = 0) in vec2 texCoord;"), "26.3 shader syntax");
        //?} else {
        /*assertFalse(shader.contains("layout(location"), "1.21.11 shader syntax");
        *///?}
    }

    private String resource(String path) throws Exception {
        try (java.io.InputStream in = getClass().getClassLoader().getResourceAsStream(path)) {
            assertNotNull(in, path);
            return new String(in.readAllBytes(), java.nio.charset.StandardCharsets.UTF_8);
        }
    }

    @Test
    void mixins_declare_require_one() throws Exception {
        List<String> expected = new ArrayList<>(Arrays.asList("CameraMixin", "ConnectScreenMixin",
                "CooldownInstanceAccessor", "DayTimeMixin",
                "EntityHitboxDebugRendererMixin",
                "GameRendererMixin", "GuiScaleMixin", "GuiTweaksMixin",
                "ItemCooldownsAccessor", "ItemEntityRendererMixin", "ItemInHandRendererMixin", "KeyMappingAccessor",
                "LevelMixin", "LevelRendererMixin", "LightmapMixin", "MenuBlurMixin", "MotionBlurMixin",
                "MouseHandlerMixin",
                "OverlayTextureAccessor", "ParticleEngineMixin", "PlayerTabOverlayMixin", "ScreenEffectRendererMixin",
                "TntRendererMixin",
                // M6
                "ChatComponentMixin", "EntityRendererMixin", "LivingEntityRendererMixin",
                "PlayerTabOverlayNamesMixin"));
        //? if <26.1 {
        /*expected.add("GlintMixin"); // 40 on 1.21.11 only: 26.3 draws the glint without a colour
        *///?}
        assertEquals(expected, MixinConfig.clientMixins());
        MixinConfig.assertEveryInjectorRequiresOne("io.github.clemensjl.hengst.mod.modern.mixin");
    }

    private static void enable(HengstCore core, String id) {
        core.activeProfile().module(id).setEnabled(true);
        core.applyConfigForTest();
    }

    private static void disable(HengstCore core, String id) {
        core.activeProfile().module(id).setEnabled(false);
        core.applyConfigForTest();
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
    private static final class FakeKey extends KeyMapping {
        int clicks;
        boolean down;

        FakeKey(String name, int code) {
            super(name, code, ModernKeys.CATEGORY);
        }

        @Override
        public boolean consumeClick() {
            if (clicks == 0) {
                return false;
            }
            clicks--;
            return true;
        }

        @Override
        public boolean isDown() {
            return down;
        }
    }

    private static FakeKey[] fakes(HengstCore core) {
        FakeKey[] maps = new FakeKey[core.keySpecs().size()];
        for (int i = 0; i < maps.length; i++) {
            maps[i] = new FakeKey(core.keySpecs().get(i).translationKey(), 3000 + 50 + i);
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

    /** One mapping per key of the core, each on its own key code, in the mod's category. */
    private static KeyMapping[] mappings(HengstCore core) {
        KeyMapping[] maps = new KeyMapping[core.keySpecs().size()];
        for (int i = 0; i < maps.length; i++) {
            maps[i] = new KeyMapping(core.keySpecs().get(i).translationKey(), 3000 + i, ModernKeys.CATEGORY);
        }
        return maps;
    }

    /** What the keyboard handler does for a press without a screen. */
    private static void press(KeyMapping m) {
        m.setDown(true);
        KeyMapping.click(m.getDefaultKey());
    }

    private static void release(KeyMapping m) {
        m.setDown(false);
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
        return workingPlatform(dir, opened, GameVersion.V1_8_9);
    }

    private static Platform workingPlatform(Path dir, UiScreen[] opened, GameVersion version) {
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
            @Override public GameVersion version() { return version; }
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
