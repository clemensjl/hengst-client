package io.github.clemensjl.hengst.mod.modern;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.BlockOutlineTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ChunkBordersTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.FullbrightTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ItemPhysicsTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ParticlesTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.TimeTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.TntCountdownTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.WeatherTweak;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.components.debug.DebugScreenEntries;
import net.minecraft.network.chat.Component;

/**
 * The adapter side of the world features of M5 on 1.21.11 and 26.3: 25 fullbright, 29 block outline, 31 item physics,
 * 32 particles, 33 time, 34 weather, 37 TNT countdown and 49 chunk borders. The mixins ask here; every answer is the
 * game's own value while the mod is off, the feature is not active (off or unsupported) or no core exists.
 *
 * <p>Every entry checks {@link HengstModernMod#ENABLED} and {@link FeatureState#on} first. A failure is a hook failure
 * (logged once, a linkage error switches the mod off) and answers with the game's value. Client (render) thread only;
 * nothing here allocates except a TNT label the first time its value is shown.
 */
public final class ModernWorld {
    /** One label per fuse tick up to the core's limit, and one for longer fuses; built on first use. */
    private static final Component[] TNT_LABELS = new Component[TntCountdownTweak.MAX_TICKS + 2];

    /** Toggles the game's chunk border renderer, as F3+G does (it also saves the debug options file). */
    private static final Runnable TOGGLE_CHUNK_BORDERS =
            () -> Minecraft.getInstance().debugEntries.toggleStatus(DebugScreenEntries.CHUNK_BORDERS);

    private ModernWorld() {}

    /** Inside HengstModernMod's hook registration. */
    static void register() {
        ClientTickEvents.END_CLIENT_TICK.register(ModernWorld::onEndTick);
    }

    private static void onEndTick(Minecraft mc) {
        if (HengstModernMod.ENABLED) {
            chunkBorders(HengstModernMod.core(), mc.player == null || mc.player.isReducedDebugInfo(),
                    TOGGLE_CHUNK_BORDERS);
        }
    }

    private static boolean active(int number, HengstCore core) {
        return HengstModernMod.ENABLED && FeatureState.on(number) && core != null;
    }

    private static void failed(Throwable e) {
        HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
    }

    /** 25, the night vision factor the lightmap is built with (0 to 1). */
    public static float nightVision(HengstCore core, float vanilla) {
        if (!active(FullbrightTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.fullbrightTweak().nightVision(vanilla);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** 29, the ARGB of the block outline's main line. */
    public static int outlineColor(HengstCore core, int vanilla) {
        if (!active(BlockOutlineTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.blockOutlineTweak().color(vanilla);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /**
     * 31, the sine of the item's bob ({@code sin * 0.1 + 0.1} is the lift): -1 while items rest, the bob's lowest point,
     * where the game's own offset puts the model on the ground.
     */
    public static float bobSin(HengstCore core, float vanilla) {
        if (!active(ItemPhysicsTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.itemPhysicsTweak().resting() ? -1f : vanilla;
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** 31, the item's turn about the vertical in radians: its own bob offset (random per item) while items rest. */
    public static float itemSpin(HengstCore core, float vanilla, float bobOffset) {
        if (!active(ItemPhysicsTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.itemPhysicsTweak().spin(vanilla, bobOffset);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** 31, whether the item is turned to lie flat; {@code usesBlockLight} marks a block (3D) model, which stands. */
    public static boolean itemFlat(HengstCore core, boolean usesBlockLight) {
        if (!active(ItemPhysicsTweak.NUMBER, core)) {
            return false;
        }
        try {
            return core.itemPhysicsTweak().layFlat(usesBlockLight);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return false;
        }
    }

    /** 31, the item's lift above its position: for a lying item from its thickness (the model's z extent). */
    public static float itemHeight(HengstCore core, float vanilla, boolean usesBlockLight, double minZ, double maxZ) {
        return itemFlat(core, usesBlockLight) ? flatHeight(minZ, maxZ) : vanilla;
    }

    /** The lift that puts a model turned flat (z becomes the vertical) on the ground, plus a hundredth against flicker. */
    static float flatHeight(double minZ, double maxZ) {
        return (float) Math.max(-minZ, maxZ) + 0.01f;
    }

    /** 32, whether a new particle is kept; the item pickup animation is not damped. */
    public static boolean keepParticle(HengstCore core, boolean pickupAnimation) {
        if (pickupAnimation || !active(ParticlesTweak.NUMBER, core)) {
            return true;
        }
        try {
            return core.particlesTweak().keep();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return true;
        }
    }

    /** 33, the client's day time in ticks as the sky and light read it. */
    public static long dayTime(HengstCore core, long vanilla) {
        if (!active(TimeTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.timeTweak().dayTime(vanilla);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** 34, the client level's rain strength (0 to 1). */
    public static float rain(HengstCore core, float vanilla) {
        if (!active(WeatherTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.weatherTweak().rain(vanilla);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** 34, the client level's thunder strength (0 to 1). */
    public static float thunder(HengstCore core, float vanilla) {
        if (!active(WeatherTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.weatherTweak().thunder(vanilla);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** 37, the coloured countdown for a primed TNT's fuse in ticks; null while the countdown is not shown. */
    public static Component tntLabel(HengstCore core, int fuseTicks) {
        if (!active(TntCountdownTweak.NUMBER, core)) {
            return null;
        }
        try {
            TntCountdownTweak t = core.tntCountdownTweak();
            if (!t.shown()) {
                return null;
            }
            int i = Math.max(0, Math.min(TntCountdownTweak.MAX_TICKS + 1, fuseTicks));
            Component c = TNT_LABELS[i];
            if (c == null) {
                c = Component.literal(t.label(fuseTicks)).withColor(t.colour(fuseTicks));
                TNT_LABELS[i] = c;
            }
            return c;
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return null;
        }
    }

    /** 49, once per client tick: one press of the key toggles the chunk borders, refused like F3+G. */
    public static void chunkBorders(HengstCore core, boolean reducedDebugInfo, Runnable toggle) {
        if (!active(ChunkBordersTweak.NUMBER, core)) {
            return;
        }
        try {
            if (core.chunkBordersTweak().takeToggle(reducedDebugInfo)) {
                toggle.run();
            }
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
    }
}
