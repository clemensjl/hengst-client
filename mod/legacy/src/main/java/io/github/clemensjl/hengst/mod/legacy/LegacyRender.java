package io.github.clemensjl.hengst.mod.legacy;

import com.mojang.blaze3d.platform.GLX;
import com.mojang.blaze3d.platform.GlStateManager;
import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.GlintColorTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.MenuBlurTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.MotionBlurTweak;
import io.github.clemensjl.hengst.mod.legacy.mixin.ShaderEffectAccessor;
import net.legacyfabric.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gl.Framebuffer;
import net.minecraft.client.gl.PostProcessShader;
import net.minecraft.client.gl.ShaderEffect;
import net.minecraft.client.util.Window;
import net.minecraft.util.Identifier;
import org.lwjgl.opengl.GL14;

/**
 * The adapter side of the render effects of M7 on 1.8.9: 28 motion blur, 40 glint colour and 48 menu blur and GUI
 * scale. The mixins ask here; every answer is the game's own value while the mod is off, the feature is not active
 * (off or locked) or no core exists.
 *
 * <ul>
 * <li>28: an own framebuffer holds the previous mixed frame. After the world it is blended over the new frame with
 * {@code GL_CONSTANT_ALPHA} (the share of the previous frame), then the result is copied back into it. Created on
 * first use and on a size change, deleted while the feature is inactive. Without framebuffer support nothing
 * happens.</li>
 * <li>40: the item glint's tint constant becomes the chosen colour; the armour glint's tint is scaled per channel.</li>
 * <li>48: the GUI scale option {@code Window} reads; 1.8.9 has no menu blur of its own, so the game's blur shader
 * ({@code shaders/post/blur.json}) runs over the frame behind a screen while a world is open. The effect is loaded
 * on first use after a resource reload (the one file access in a frame, spec 7.10) and not again after a failure
 * until the next reload.</li>
 * </ul>
 *
 * <p>Every entry checks {@link HengstLegacyMod#ENABLED} and {@link FeatureState#on} first. A failure is a hook failure
 * (logged once, a linkage error switches the mod off) and answers with the game's value. Client (render) thread only;
 * nothing here allocates except framebuffers and the blur effect when they are (re)created.
 */
public final class LegacyRender {
    private static final int GL_CONSTANT_ALPHA = 0x8003;
    private static final int GL_ONE_MINUS_CONSTANT_ALPHA = 0x8004;
    private static final Identifier BLUR = new Identifier("shaders/post/blur.json");

    /** The previous mixed frame of the motion blur, or null. */
    private static Framebuffer previous;
    /** The menu blur effect, its size, the resource generation it was loaded in and whether that load failed. */
    private static ShaderEffect blur;
    private static int blurWidth;
    private static int blurHeight;
    private static long blurGeneration = -1;
    private static float blurRadius = -1f;

    /** The game's scale option and the scale in effect at the last tick; MIN_VALUE before the first. */
    private static int lastGameScale = Integer.MIN_VALUE;
    private static int lastScale = Integer.MIN_VALUE;

    private LegacyRender() {}

    /** Inside HengstLegacyMod's hook registration, after the core's tick. */
    static void register() {
        ClientTickEvents.END_CLIENT_TICK.register(LegacyRender::onEndTick);
    }

    private static void onEndTick(MinecraftClient client) {
        if (HengstLegacyMod.ENABLED) {
            guiScaleTick(HengstLegacyMod.core(), client.options.guiScale, () -> rebuildScreen(client));
        }
    }

    /** As the game's video settings do after a GUI scale change: the open screen is laid out again. */
    private static void rebuildScreen(MinecraftClient client) {
        if (client.currentScreen != null) {
            Window window = new Window(client);
            client.currentScreen.init(client, window.getWidth(), window.getHeight());
        }
    }

    private static boolean active(int number, HengstCore core) {
        return HengstLegacyMod.ENABLED && FeatureState.on(number) && core != null;
    }

    private static void failed(Throwable e) {
        HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
    }

    /** 28, the share of the previous frame, 0 for no motion blur. */
    public static float motionBlend(HengstCore core) {
        if (!active(MotionBlurTweak.NUMBER, core)) {
            return 0f;
        }
        try {
            return core.motionBlurTweak().blend();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return 0f;
        }
    }

    /** 40, the item glint's ARGB tint for the game's (-8372020). */
    public static int itemGlint(HengstCore core, int vanilla) {
        if (!active(GlintColorTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return vanilla & 0xFF000000 | core.glintColorTweak().rgb(vanilla & 0xFFFFFF);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** 40, the factor on the armour glint's channel {@code c} (0 red, 1 green, 2 blue); 1 for the game's. */
    public static float armorGlintFactor(HengstCore core, int c) {
        if (!active(GlintColorTweak.NUMBER, core)) {
            return 1f;
        }
        try {
            return core.glintColorTweak().factor(c);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return 1f;
        }
    }

    /** 48, the radius of the game's blur shader behind screens: twice the blur (the shader's own 20 is 10), 0 none. */
    public static float menuBlurRadius(HengstCore core) {
        if (!active(MenuBlurTweak.NUMBER, core)) {
            return 0f;
        }
        try {
            return 2f * core.menuBlurTweak().blur(0);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return 0f;
        }
    }

    /** 48, the GUI scale option {@code Window} computes the scale from (0 auto). */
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
     * 48, end of tick: lays an open screen out again once when the scale in effect changed while the game's own option
     * stayed (the mod's value was set, changed or switched off). A change of the game's option rebuilds through the
     * game itself.
     */
    static void guiScaleTick(HengstCore core, int gameScale, Runnable rebuild) {
        if (!HengstLegacyMod.ENABLED || core == null) {
            return;
        }
        int scale = guiScale(core, gameScale);
        boolean changed = lastScale != Integer.MIN_VALUE && gameScale == lastGameScale && scale != lastScale;
        lastGameScale = gameScale;
        lastScale = scale;
        if (changed) {
            try {
                rebuild.run();
            } catch (RuntimeException | LinkageError e) {
                failed(e);
            }
        }
    }

    /**
     * 28, right after the world is drawn into the main framebuffer (which is bound): blends the previous frame over it
     * and keeps the result as the next previous frame. Inactive, the own framebuffer is deleted.
     */
    public static void afterWorld(MinecraftClient client, HengstCore core) {
        float share = motionBlend(core);
        if (share <= 0f) {
            if (previous != null) {
                deletePrevious();
            }
            return;
        }
        try {
            if (!GLX.supportsFbo()) {
                return;
            }
            Framebuffer main = client.getFramebuffer();
            int w = main.viewportWidth;
            int h = main.viewportHeight;
            boolean fresh = previous == null || previous.viewportWidth != w || previous.viewportHeight != h;
            if (fresh) {
                if (previous != null) {
                    previous.delete();
                }
                previous = new Framebuffer(w, h, false);
            }
            GlStateManager.matrixMode(5889);
            GlStateManager.pushMatrix();
            GlStateManager.matrixMode(5888);
            GlStateManager.pushMatrix();
            if (!fresh) {
                main.bind(true);
                GlStateManager.enableBlend();
                GlStateManager.blendFunc(GL_CONSTANT_ALPHA, GL_ONE_MINUS_CONSTANT_ALPHA);
                GL14.glBlendColor(0f, 0f, 0f, share);
                previous.drawInternal(w, h, false);
                GL14.glBlendColor(0f, 0f, 0f, 0f);
            }
            GlStateManager.disableBlend();
            previous.bind(true);
            main.drawInternal(w, h, false);
            main.bind(true);
            GlStateManager.blendFunc(770, 771);
            GlStateManager.enableDepthTest();
            GlStateManager.enableAlphaTest();
            GlStateManager.color(1f, 1f, 1f, 1f);
            GlStateManager.matrixMode(5889);
            GlStateManager.popMatrix();
            GlStateManager.matrixMode(5888);
            GlStateManager.popMatrix();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
    }

    private static void deletePrevious() {
        try {
            previous.delete();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
        previous = null;
    }

    /**
     * 48, at the start of {@code Screen.renderBackground} while a world is open: the game's blur shader over the main
     * framebuffer, then the main framebuffer bound again for the screen. Inactive or at blur 0, the effect is freed.
     */
    public static void blurBehindScreen(MinecraftClient client, HengstCore core) {
        float radius = menuBlurRadius(core);
        if (radius <= 0f) {
            if (blur != null) {
                freeBlur();
            }
            return;
        }
        try {
            if (!GLX.supportsFbo() || !GLX.shadersSupported) {
                return;
            }
            Framebuffer main = client.getFramebuffer();
            long generation = LegacyPlatform.resourceGeneration();
            if (generation != blurGeneration) {
                if (blur != null) {
                    freeBlur();
                }
                blurGeneration = generation; // one attempt per resource reload, also after a failure
                blur = new ShaderEffect(client.getTextureManager(), client.getResourceManager(), main, BLUR);
                blurWidth = -1;
                blurRadius = -1f;
            }
            if (blur == null) {
                return;
            }
            if (main.textureWidth != blurWidth || main.textureHeight != blurHeight) {
                blur.setupDimensions(client.width, client.height);
                blurWidth = main.textureWidth;
                blurHeight = main.textureHeight;
            }
            if (radius != blurRadius) {
                for (PostProcessShader pass : ((ShaderEffectAccessor) blur).hengst$passes()) {
                    pass.getProgram().getUniformByNameOrDummy("Radius").set(radius);
                }
                blurRadius = radius;
            }
            GlStateManager.matrixMode(5890);
            GlStateManager.pushMatrix();
            GlStateManager.loadIdentity();
            blur.render(0f);
            GlStateManager.popMatrix();
            main.bind(true);
        } catch (java.io.IOException | com.google.gson.JsonSyntaxException e) {
            blur = null; // the pack's or the game's file is unusable; tried again after the next reload
            failed(e);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
    }

    private static void freeBlur() {
        try {
            blur.disable();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
        blur = null;
        blurGeneration = -1;
    }
}
