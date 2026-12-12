package io.github.clemensjl.hengst.mod.common;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.GlintColorTweak;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.restrict.Lockable;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import io.github.clemensjl.hengst.mod.common.testutil.FakeTime;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Instant;
import java.time.ZoneOffset;
import java.util.List;
import org.junit.jupiter.api.BeforeEach;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** The M7 render tweaks as the adapters use them. */
class HengstCoreRenderTest {
    private static final String[] IDS = {"motion_blur", "glint_color", "menu_blur"};

    @TempDir Path dir;
    FakePlatform platform;
    HengstCore core;

    @BeforeEach void setUp() {
        platform = new FakePlatform(dir);
        platform.inWorld = true;
        platform.worldIdentity = new Object();
        core = HengstCore.start(platform, new FakeTime(),
                Clock.fixed(Instant.parse("2026-12-06T10:15:30Z"), ZoneOffset.UTC));
    }

    @Test void the_catalog_lists_the_m7_features_in_number_order_in_the_visual_group() {
        List<Feature> all = FeatureCatalog.create();
        int found = 0;
        for (int i = 0; i < all.size(); i++) {
            Feature f = all.get(i);
            for (String id : IDS) {
                if (!f.id().equals(id)) continue;
                found++;
                assertEquals(FeatureGroup.VISUAL, f.group(), id);
                assertTrue(all.get(i - 1).number() < f.number(), id + " after " + all.get(i - 1).id());
                assertTrue(i + 1 == all.size() || all.get(i + 1).number() > f.number(), id + " before the next");
            }
        }
        assertEquals(IDS.length, found);
    }

    @Test void no_m7_feature_is_lockable() {
        for (String id : IDS) assertFalse(Lockable.is(id), id + ": spec 9.1 lists no M7 feature");
    }

    @Test void every_m7_feature_is_off_on_first_start_and_answers_the_game() {
        for (String id : IDS) assertFalse(core.activeProfile().module(id).enabled(), id);
        assertEquals(-1, core.motionBlurTweak().level());
        assertEquals(0f, core.motionBlurTweak().blend());
        assertEquals(GlintColorTweak.GAME_RGB, core.glintColorTweak().rgb(GlintColorTweak.GAME_RGB));
        assertEquals(1f, core.glintColorTweak().factor(2));
        assertEquals(6, core.menuBlurTweak().blur(6));
        assertEquals(2, core.menuBlurTweak().guiScale(2));
    }

    @Test void switched_on_the_tweaks_answer_from_their_options() {
        for (String id : IDS) core.activeProfile().module(id).setEnabled(true);
        core.activeProfile().module("motion_blur").setOption("strength", "high");
        core.activeProfile().module("glint_color").setOption("colour", "lime");
        core.activeProfile().module("menu_blur").setOption("gui_scale", "2");
        core.applyConfigForTest();
        assertEquals(2, core.motionBlurTweak().level());
        assertEquals(0x40E020, core.glintColorTweak().rgb(GlintColorTweak.GAME_RGB));
        assertEquals(5, core.menuBlurTweak().blur(9));
        assertEquals(2, core.menuBlurTweak().guiScale(0));
        core.activeProfile().module("motion_blur").setEnabled(false);
        core.applyConfigForTest();
        assertEquals(-1, core.motionBlurTweak().level(), "switched off: no effect");
    }

    @Test void glint_colour_is_not_offered_on_26_3() {
        Feature glint = null;
        for (Feature f : FeatureCatalog.create()) if (f.id().equals("glint_color")) glint = f;
        assertFalse(glint.supports(GameVersion.V26_3));
        assertTrue(glint.supports(GameVersion.V1_8_9));
        assertTrue(glint.supports(GameVersion.V1_21_11));
    }
}
