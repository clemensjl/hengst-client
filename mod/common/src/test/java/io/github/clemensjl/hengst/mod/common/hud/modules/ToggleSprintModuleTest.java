package io.github.clemensjl.hengst.mod.common.hud.modules;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.I18n;
import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.DefaultKey;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.hud.CpsCounter;
import io.github.clemensjl.hengst.mod.common.hud.FrameCounter;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import io.github.clemensjl.hengst.mod.common.testutil.TestContexts;
import java.nio.file.Path;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

class ToggleSprintModuleTest {
    @TempDir Path dir;
    FakePlatform platform;
    FakeTime time;
    HudContext ctx;
    ModuleConfig cfg;
    ToggleSprintModule toggle;

    @BeforeEach
    void setUp() {
        platform = new FakePlatform(dir);
        platform.inWorld = true;
        time = new FakeTime();
        ctx = TestContexts.context(platform, time, new FrameCounter(time), new CpsCounter(time));
        ctx.setI18n(I18n.load("en_us"));
        cfg = ModuleConfig.defaults();
        toggle = new ToggleSprintModule();
        toggle.onConfigChanged(cfg);
    }

    private String tick() {
        toggle.tick(ctx, cfg);
        return toggle.text();
    }

    private void press(int key) {
        toggle.onKey(key, true, time.now);
    }

    @Test
    void identity_options_keys_and_default_place() {
        assertEquals("toggle_sprint", toggle.id());
        assertEquals(41, toggle.number());
        assertEquals(FeatureGroup.COMFORT, toggle.group());
        for (GameVersion v : GameVersion.values()) {
            assertTrue(toggle.supports(v), v.toString());
        }
        assertEquals(Anchor.TOP_LEFT, toggle.defaultAnchor());
        assertEquals(2, toggle.defaultOffsetX());
        assertEquals(86, toggle.defaultOffsetY());
        assertEquals(1, toggle.options().size());
        assertEquals("always_sprint", toggle.options().get(0).key());
        assertEquals(Boolean.FALSE, toggle.options().get(0).defaultValue());
        assertEquals(2, toggle.keys().size());
        KeySpec sprint = toggle.keys().get(0);
        KeySpec sneak = toggle.keys().get(1);
        assertEquals("toggle_sprint.sprint", sprint.id());
        assertEquals("toggle_sprint.sneak", sneak.id());
        assertEquals(DefaultKey.NONE, sprint.defaultKey());
        assertEquals(KeySpec.Mode.PRESS, sneak.mode());
        assertEquals("hengst.hint.toggle_sprint", toggle.hintKey());
    }

    @Test
    void the_keys_toggle_what_the_module_holds_down() {
        assertFalse(toggle.sprintHeld());
        assertFalse(toggle.sneakHeld());
        assertEquals("", tick());
        press(0);
        assertTrue(toggle.sprintHeld());
        assertEquals("Sprinting", tick());
        press(1);
        assertTrue(toggle.sneakHeld());
        assertEquals("Sneaking", tick(), "sneaking stops a sprint, so the sneak line wins");
        press(1);
        press(0);
        assertFalse(toggle.sprintHeld());
        assertFalse(toggle.sneakHeld());
        assertEquals("", tick());
        toggle.onKey(0, false, time.now); // a release does nothing
        assertFalse(toggle.sprintHeld());
    }

    @Test
    void always_sprint_holds_sprint_without_a_key() {
        cfg.setOption("always_sprint", true);
        toggle.onConfigChanged(cfg);
        assertTrue(toggle.sprintHeld());
        assertEquals("Auto sprint", tick());
        press(0); // the toggle does not switch "always" off
        assertTrue(toggle.sprintHeld());
    }

    @Test
    void switching_off_drops_both_toggles() {
        press(0);
        press(1);
        ModuleConfig off = ModuleConfig.defaults();
        off.setEnabled(false);
        toggle.onConfigChanged(off);
        assertFalse(toggle.sprintHeld());
        assertFalse(toggle.sneakHeld());
    }

    @Test
    void the_text_follows_the_language_and_has_no_size_when_nothing_is_held() {
        assertEquals(0, toggle.width(new FakeCanvas(), cfg));
        press(1);
        assertEquals("Sneaking", tick());
        ctx.setI18n(I18n.load("de_de"));
        assertEquals("Schleichen", tick());
    }
}
