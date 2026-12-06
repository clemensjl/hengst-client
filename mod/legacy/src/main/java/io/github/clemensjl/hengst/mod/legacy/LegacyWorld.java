package io.github.clemensjl.hengst.mod.legacy;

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
import net.legacyfabric.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.minecraft.client.MinecraftClient;

/**
 * The adapter side of the world features of M5 on 1.8.9: 25 fullbright, 29 block outline, 31 item physics, 32
 * particles, 33 time, 34 weather, 37 TNT countdown and 49 chunk borders. The mixins ask here; every answer is the
 * game's own value while the mod is off, the feature is not active (off or unsupported) or no core exists.
 *
 * <p>Every entry checks {@link HengstLegacyMod#ENABLED} and {@link FeatureState#on} first. A failure is a hook failure
 * (logged once, a linkage error switches the mod off) and answers with the game's value. Client (render) thread only;
 * nothing here allocates except a TNT label the first time its value is shown.
 */
public final class LegacyWorld {
    /** Lift of a flat item over its position: half its thickness (1/16 at the ground scale 0.5) plus a little. */
    public static final float FLAT_LIFT = 0.02f;
    /** Colour code by the core's countdown colour: green, yellow, red. */
    private static final String GREEN = "§a";
    private static final String YELLOW = "§e";
    private static final String RED = "§c";
    /** One label per fuse tick up to the core's limit, and one for longer fuses; built on first use. */
    private static final String[] TNT_LABELS = new String[TntCountdownTweak.MAX_TICKS + 2];

    /** Whether the own chunk border lines are shown (1.8.9 has no renderer of its own); reset while 49 is not active. */
    private static boolean bordersOn;

    private LegacyWorld() {}

    /** Inside HengstLegacyMod's hook registration, after the core's tick. */
    static void register() {
        ClientTickEvents.END_CLIENT_TICK.register(LegacyWorld::onEndTick);
    }

    private static void onEndTick(MinecraftClient client) {
        if (HengstLegacyMod.ENABLED) {
            chunkBorders(HengstLegacyMod.core(), reducedDebugInfo(client));
        }
    }

    /** Whether the server asked for reduced debug info (or no player exists): then no chunk borders, as with F3. */
    public static boolean reducedDebugInfo(MinecraftClient client) {
        return client.player == null || client.player.getReducedDebugInfo();
    }

    private static boolean active(int number, HengstCore core) {
        return HengstLegacyMod.ENABLED && FeatureState.on(number) && core != null;
    }

    private static void failed(Throwable e) {
        HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
    }

    /** 25, whether the lightmap mixes in night vision: the player's effect, or fullbright. */
    public static boolean nightVisionOn(HengstCore core, boolean vanilla) {
        if (vanilla || !active(FullbrightTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.fullbrightTweak().nightVision(0f) > 0f;
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** 25, the night vision factor the lightmap is built with (0 to 1); 0 stands for "no effect". */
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

    /** 29, the ARGB of the block outline. */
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

    /** 31, the sine of the item's bob: -1 while items rest, the bob's lowest point, where the item touches the ground. */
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

    /** 31, the item's turn about the vertical in degrees: its own hover height (radians, random per item) at rest. */
    public static float itemSpin(HengstCore core, float vanilla, float hoverHeight) {
        if (!active(ItemPhysicsTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.itemPhysicsTweak().spin(vanilla, hoverHeight * (180.0F / (float) Math.PI));
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** 31, whether the item is turned to lie flat; a model with depth (a block) stands. */
    public static boolean itemFlat(HengstCore core, boolean hasDepth) {
        if (!active(ItemPhysicsTweak.NUMBER, core)) {
            return false;
        }
        try {
            return core.itemPhysicsTweak().layFlat(hasDepth);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return false;
        }
    }

    /** 31, the height the item is drawn at: a lying item just above its position {@code y}. */
    public static float itemLift(HengstCore core, float vanilla, boolean hasDepth, float y) {
        return itemFlat(core, hasDepth) ? y + FLAT_LIFT : vanilla;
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

    /** 33, the client's time of day in ticks as the sky angle reads it. */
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

    /** 34, the client world's rain strength (0 to 1). */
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

    /** 34, the client world's thunder strength (0 to 1). */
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

    /** 37, the countdown for a primed TNT's fuse in ticks with its colour code; null while it is not shown. */
    public static String tntLabel(HengstCore core, int fuseTicks) {
        if (!active(TntCountdownTweak.NUMBER, core)) {
            return null;
        }
        try {
            TntCountdownTweak t = core.tntCountdownTweak();
            if (!t.shown()) {
                return null;
            }
            int i = Math.max(0, Math.min(TntCountdownTweak.MAX_TICKS + 1, fuseTicks));
            String s = TNT_LABELS[i];
            if (s == null) {
                int c = t.colour(fuseTicks);
                s = (c == 0x55FF55 ? GREEN : c == 0xFFFF55 ? YELLOW : RED) + t.label(fuseTicks);
                TNT_LABELS[i] = s;
            }
            return s;
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return null;
        }
    }

    /** 49, once per client tick: one press of the key shows or hides the chunk borders; refused with reduced info. */
    public static void chunkBorders(HengstCore core, boolean reducedDebugInfo) {
        if (!active(ChunkBordersTweak.NUMBER, core)) {
            bordersOn = false;
            return;
        }
        try {
            if (core.chunkBordersTweak().takeToggle(reducedDebugInfo)) {
                bordersOn = !bordersOn;
            }
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
    }

    /** 49, per frame: whether the chunk border lines are drawn. */
    public static boolean bordersShown(HengstCore core, boolean reducedDebugInfo) {
        return bordersOn && !reducedDebugInfo && active(ChunkBordersTweak.NUMBER, core);
    }
}
