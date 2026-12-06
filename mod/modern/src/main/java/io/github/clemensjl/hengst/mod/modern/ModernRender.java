package io.github.clemensjl.hengst.mod.modern;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.MenuBlurTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.MotionBlurTweak;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.minecraft.client.Minecraft;
import net.minecraft.resources.Identifier;
//? if <26.1 {
/*import io.github.clemensjl.hengst.mod.common.feature.tweaks.GlintColorTweak;
import org.joml.Vector4f;
import org.joml.Vector4fc;
*///?}

/**
 * The adapter side of the render effects of M7 on 1.21.11 and 26.3: 28 motion blur, 40 glint colour (1.21.11 only)
 * and 48 menu blur and GUI scale. The mixins ask here; every answer is the game's own value while the mod is off, the
 * feature is not active (off, unsupported or locked) or no core exists.
 *
 * <ul>
 * <li>28: one post effect per strength level, shipped as resources ({@code assets/hengst/post_effect}). Both nodes
 * ship the same resources; each uses the effects whose fragment shader is written in its own shader syntax. 26.3 adds
 * the id to the game's requested post effects, 1.21.11 runs the chain after the world like the spectator effect.</li>
 * <li>40: 1.21.11 draws the purple glint texture with a white colour modulator; the modulator becomes the tweak's
 * per-channel factor. The vector is built on a configuration change only.</li>
 * <li>48: the blur and the GUI scale replace the game's values where the game reads them; a change of the mod's scale
 * resizes the GUI once (end of tick).</li>
 * </ul>
 *
 * <p>Every entry checks {@link HengstModernMod#ENABLED} and {@link FeatureState#on} first. A failure is a hook failure
 * (logged once, a linkage error switches the mod off) and answers with the game's value. Client (render) thread only;
 * nothing here allocates.
 */
public final class ModernRender {
    //? if >=26.1 {
    private static final String SHADER_TAG = "26_3";
    //?} else {
    /*private static final String SHADER_TAG = "1_21_11";
    *///?}
    private static final Identifier[] EFFECTS = new Identifier[MotionBlurTweak.LEVELS];

    static {
        for (int level = 0; level < EFFECTS.length; level++) {
            EFFECTS[level] = Identifier.fromNamespaceAndPath("hengst", "motion_blur_" + SHADER_TAG + "_" + level);
        }
    }

    /** The resize the game runs when its own GUI scale option changes. */
    private static final Runnable RESIZE = () -> {
        //? if >=26.1 {
        Minecraft.getInstance().resizeGui();
        //?} else {
        /*Minecraft.getInstance().resizeDisplay();
        *///?}
    };

    /** The game's scale option and the scale in effect at the last tick; MIN_VALUE before the first. */
    private static int lastGameScale = Integer.MIN_VALUE;
    private static int lastScale = Integer.MIN_VALUE;

    //? if <26.1 {
    /*private static final Vector4f GLINT = new Vector4f(1f, 1f, 1f, 1f);
    *///?}

    private ModernRender() {}

    /** Inside HengstModernMod's hook registration. */
    static void register() {
        ClientTickEvents.END_CLIENT_TICK.register(ModernRender::onEndTick);
    }

    private static void onEndTick(Minecraft mc) {
        if (HengstModernMod.ENABLED) {
            guiScaleTick(HengstModernMod.core(), mc.options.guiScale().get(), RESIZE);
        }
    }

    private static boolean active(int number, HengstCore core) {
        return HengstModernMod.ENABLED && FeatureState.on(number) && core != null;
    }

    private static void failed(Throwable e) {
        HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
    }

    /** The post effect of a strength level. */
    static Identifier effectId(int level) {
        return EFFECTS[level];
    }

    /** 28, the motion blur post effect to run this frame, or null for none. */
    public static Identifier motionBlurEffect(HengstCore core) {
        if (!active(MotionBlurTweak.NUMBER, core)) {
            return null;
        }
        try {
            int level = core.motionBlurTweak().level();
            return level < 0 ? null : EFFECTS[level];
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return null;
        }
    }

    /** 48, the menu blur radius the game reads. */
    public static int menuBlur(HengstCore core, int vanilla) {
        if (!active(MenuBlurTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.menuBlurTweak().blur(vanilla);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** 48, the GUI scale option the game computes the GUI scale from (0 auto). */
    public static int guiScale(HengstCore core, int vanilla) {
        if (!active(MenuBlurTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.menuBlurTweak().guiScale(vanilla);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /**
     * 48, end of tick: resizes the GUI once when the scale in effect changed while the game's own option stayed (the
     * mod's value was set, changed or switched off). A change of the game's option resizes through the game itself.
     */
    static void guiScaleTick(HengstCore core, int gameScale, Runnable resize) {
        if (!HengstModernMod.ENABLED || core == null) {
            return;
        }
        int scale = guiScale(core, gameScale);
        boolean changed = lastScale != Integer.MIN_VALUE && gameScale == lastGameScale && scale != lastScale;
        lastGameScale = gameScale;
        lastScale = scale;
        if (changed) {
            try {
                resize.run();
            } catch (RuntimeException | LinkageError e) {
                failed(e);
            }
        }
    }

    //? if <26.1 {
    /*// 28 on 1.21.11, after the world and the entity outline: runs the level's chain like the spectator effect. A chain
    // that fails to compile is null from then on (the game caches the failure and logs it once).
    public static void processMotionBlur(Minecraft mc, com.mojang.blaze3d.resource.CrossFrameResourcePool pool) {
        Identifier id = motionBlurEffect(HengstModernMod.core());
        if (id == null) {
            return;
        }
        try {
            net.minecraft.client.renderer.PostChain chain = mc.getShaderManager().getPostChain(id,
                    net.minecraft.client.renderer.LevelTargetBundle.MAIN_TARGETS);
            if (chain != null) {
                chain.process(mc.getMainRenderTarget(), pool);
            }
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
    }

    // 40, the colour modulator of a glint draw: the game's white turned into the chosen colour.
    public static Vector4fc glintModulator(HengstCore core, Vector4fc vanilla) {
        if (!active(GlintColorTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            GlintColorTweak t = core.glintColorTweak();
            return GLINT.set(vanilla.x() * t.factor(0), vanilla.y() * t.factor(1), vanilla.z() * t.factor(2),
                    vanilla.w());
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }
    *///?}
}
