package io.github.clemensjl.hengst.mod.common;

import io.github.clemensjl.hengst.mod.common.chat.AutoTextFeature;
import io.github.clemensjl.hengst.mod.common.chat.ChatTweak;
import io.github.clemensjl.hengst.mod.common.chat.NametagTweak;
import io.github.clemensjl.hengst.mod.common.chat.NickHiderTweak;
import io.github.clemensjl.hengst.mod.common.feature.DefaultKey;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.BossBarTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.CrosshairTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.FreelookTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.HitColorTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.HitboxTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.StaticFovTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ZoomTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.BlockOutlineTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ChunkBordersTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.FullbrightTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ItemPhysicsTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ParticlesTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.TimeTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.TntCountdownTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.WeatherTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.GlintColorTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.MenuBlurTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.MotionBlurTweak;
import io.github.clemensjl.hengst.mod.common.hud.modules.ReachModule;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.OldAnimationsTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.OverlaysTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.SaturationTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ScoreboardTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.TabPingTweak;
import io.github.clemensjl.hengst.mod.common.hud.modules.ArmorModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.ClockModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.ComboModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.CooldownsModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.CoordinatesModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.CpsModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.DirectionModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.FpsModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.ItemCounterModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.KeystrokesModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.MemoryModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.PingModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.PotionEffectsModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.ResourcePackModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.ServerAddressModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.SpeedModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.StopwatchModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.ToggleSprintModule;
import io.github.clemensjl.hengst.mod.common.map.MinimapModule;
import io.github.clemensjl.hengst.mod.common.map.WaypointsFeature;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.shots.ScreenshotsFeature;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/** Every feature of the mod, in number order. The one place a new feature is listed. Cold path. */
public final class FeatureCatalog {
    private FeatureCatalog() {}

    /** New instances of all features in number order. */
    public static List<Feature> create() {
        List<Feature> all = new ArrayList<Feature>();
        all.add(new FpsModule());
        all.add(new CpsModule());
        all.add(new KeystrokesModule());
        all.add(new ArmorModule());
        all.add(new PotionEffectsModule());
        all.add(new CoordinatesModule());
        all.add(new DirectionModule());
        all.add(new PingModule());
        all.add(new ClockModule());
        all.add(new ServerAddressModule());
        all.add(new MemoryModule());
        all.add(new ComboModule());
        all.add(new ReachModule());
        all.add(new ItemCounterModule());
        all.add(new SpeedModule());
        all.add(new ResourcePackModule());
        all.add(new ScoreboardTweak());
        all.add(new BossBarTweak());
        all.add(new TabPingTweak());
        all.add(new SaturationTweak());
        all.add(new StopwatchModule());
        all.add(new CooldownsModule());
        all.add(new ZoomTweak());
        all.add(new FreelookTweak());
        all.add(new FullbrightTweak());
        all.add(new CrosshairTweak());
        all.add(new HitColorTweak());
        all.add(new MotionBlurTweak());
        all.add(new BlockOutlineTweak());
        all.add(new OldAnimationsTweak());
        all.add(new ItemPhysicsTweak());
        all.add(new ParticlesTweak());
        all.add(new TimeTweak());
        all.add(new WeatherTweak());
        all.add(new NametagTweak());
        all.add(new HitboxTweak());
        all.add(new TntCountdownTweak());
        all.add(new OverlaysTweak());
        all.add(new StaticFovTweak());
        all.add(new GlintColorTweak());
        all.add(new ToggleSprintModule());
        all.add(new ChatTweak());
        all.add(new ScreenshotsFeature());
        all.add(new WaypointsFeature());
        all.add(new MinimapModule());
        all.add(new AutoTextFeature());
        all.add(new NickHiderTweak());
        all.add(new MenuBlurTweak());
        all.add(new ChunkBordersTweak());
        return all;
    }

    /** The two core keys, index 0 and 1 of every key list; owned by no feature. */
    static List<KeySpec> coreKeys() {
        List<KeySpec> keys = new ArrayList<KeySpec>(2);
        keys.add(new KeySpec("settings", DefaultKey.RIGHT_SHIFT, KeySpec.Mode.PRESS));
        keys.add(new KeySpec("hud_editor", DefaultKey.NONE, KeySpec.Mode.PRESS));
        return keys;
    }

    /**
     * The key bindings for {@code version}: the core keys {@code settings} (index 0) and {@code hud_editor} (index 1),
     * then the keys of the features that version supports, in number order.
     */
    public static List<KeySpec> keys(GameVersion version) {
        List<KeySpec> keys = coreKeys();
        for (Feature f : create()) {
            if (f.supports(version)) {
                keys.addAll(f.keys());
            }
        }
        return Collections.unmodifiableList(keys);
    }
}
