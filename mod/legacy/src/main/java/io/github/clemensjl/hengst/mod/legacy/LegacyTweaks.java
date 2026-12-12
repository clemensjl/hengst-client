package io.github.clemensjl.hengst.mod.legacy;

import com.mojang.blaze3d.platform.GlStateManager;
import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.BossBarTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.CrosshairTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.OverlaysTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.SaturationTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ScoreboardTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.TabPingTweak;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gui.DrawableHelper;
import net.minecraft.entity.effect.StatusEffect;
import net.minecraft.entity.player.ClientPlayerEntity;

/**
 * The adapter side of the six vanilla tweaks of M2 on 1.8.9 (17 scoreboard, 18 boss bar, 19 player list ping, 20
 * saturation, 26 crosshair, 38 overlays without the shield, which 1.8.9 does not have): the answers the mixins ask for.
 *
 * <p>Every entry checks {@link HengstLegacyMod#ENABLED} and {@link FeatureState#on} first and answers with the game's
 * own value while either is false (and without a core), so a tweak that is off or locked on this server costs one
 * field read and one volatile read and changes nothing. A failure is a hook failure (logged once, a linkage error
 * switches the mod off) and also answers with the game's value. Client thread only; nothing here allocates.
 */
public final class LegacyTweaks {
    private static final LegacyCanvas CANVAS = new LegacyCanvas();
    private static final String NO_TEXT = "";

    private LegacyTweaks() {}

    /** True while the mod runs, the tweak is active and a core exists: one field and one volatile read. */
    static boolean active(int number, HengstCore core) {
        return HengstLegacyMod.ENABLED && FeatureState.on(number) && core != null;
    }

    private static void failed(Throwable e) {
        HengstLegacyMod.onHookFailure(HengstLegacyMod.SITE_TWEAKS, e);
    }

    // ----- 17 scoreboard -----

    /**
     * 17, at the head of the sidebar method: pushes the transform (scale about the right edge and the middle, offset_y)
     * and returns true, or false (nothing pushed) while inactive. {@link #popTransform} at its end.
     */
    public static boolean pushScoreboard(HengstCore core, int width, int height) {
        if (!active(ScoreboardTweak.NUMBER, core)) {
            return false;
        }
        try {
            ScoreboardTweak t = core.scoreboardTweak();
            return push(t.translateX(width), t.translateY(height), t.scale());
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return false;
        }
    }

    /** 17, from the sidebar's background fills: the game's colour with the option's opacity. */
    public static int scoreboardBackground(HengstCore core, int vanillaArgb) {
        if (!active(ScoreboardTweak.NUMBER, core)) {
            return vanillaArgb;
        }
        try {
            return core.scoreboardTweak().background(vanillaArgb);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanillaArgb;
        }
    }

    /** 17, from the sidebar's score text: an empty string while hide_numbers is on, else the game's text. */
    public static String scoreText(HengstCore core, String vanilla) {
        if (!active(ScoreboardTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return core.scoreboardTweak().hidesNumbers() ? NO_TEXT : vanilla;
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    // ----- 18 boss bar -----

    /** 18: true while the boss bar is hidden. */
    public static boolean bossBarHidden(HengstCore core) {
        if (!active(BossBarTweak.NUMBER, core)) {
            return false;
        }
        try {
            return core.bossBarTweak().hidden();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return false;
        }
    }

    /** 18, at the head of the boss bar method: like {@link #pushScoreboard}, about the top centre. */
    public static boolean pushBossBar(HengstCore core) {
        if (!active(BossBarTweak.NUMBER, core)) {
            return false;
        }
        try {
            BossBarTweak t = core.bossBarTweak();
            return push(t.translateX(guiWidth(MinecraftClient.getInstance())), t.translateY(), t.scale());
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return false;
        }
    }

    private static boolean push(float tx, float ty, float scale) {
        GlStateManager.pushMatrix();
        GlStateManager.translate(tx, ty, 0.0F);
        GlStateManager.scale(scale, scale, 1.0F);
        return true;
    }

    /** The end of a method whose head pushed a transform. */
    public static void popTransform() {
        GlStateManager.popMatrix();
    }

    // ----- 19 player list ping -----

    /**
     * 19, from the head of the game's latency icon method: draws the latency as a number, right-aligned to the icon's
     * right edge ({@code x + width - 1}), the way the list draws the names ({@code drawWithShadow}), and returns true so
     * the icon is skipped; false (icon drawn) while inactive.
     */
    public static boolean drawPingNumber(HengstCore core, int width, int x, int y, int latency) {
        if (!active(TabPingTweak.NUMBER, core)) {
            return false;
        }
        try {
            TabPingTweak t = core.tabPingTweak();
            TextRenderer font = MinecraftClient.getInstance().textRenderer;
            String text = t.text(latency);
            font.drawWithShadow(text, (float) (x + width - 1 - font.getStringWidth(text)), (float) y, t.colour(latency));
            return true;
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return false;
        }
    }

    /** 19, the list's 13 pixels per slot for the 10 pixel icon, grown by what "9999+" needs beyond the icon. */
    public static int pingColumn(HengstCore core, int vanilla) {
        if (!active(TabPingTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            TabPingTweak t = core.tabPingTweak();
            int widest = MinecraftClient.getInstance().textRenderer.getStringWidth(t.text(TabPingTweak.MAX + 1));
            return vanilla + Math.max(0, widest - 10);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    // ----- 20 saturation -----

    /**
     * 20, at the end of the status bars: the core draws next to the hunger bar. The canvas leaves blending off and
     * the font texture bound; vanilla disables blending right after this method, and the experience and jump bars
     * that follow bind the icons texture themselves.
     */
    public static void saturation(HengstCore core) {
        if (!active(SaturationTweak.NUMBER, core)) {
            return;
        }
        try {
            begin(MinecraftClient.getInstance());
            core.onSaturationRender(CANVAS);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
    }

    // ----- 26 crosshair -----

    /**
     * 26, from the crosshair's draw call (only reached where vanilla draws its crosshair): the core draws its own and
     * the game's is skipped (false). Afterwards the state vanilla's boss bar expects is restored: blending on, the
     * icons texture bound. True (vanilla draws) while inactive.
     */
    public static boolean drawVanillaCrosshair(HengstCore core) {
        if (!active(CrosshairTweak.NUMBER, core)) {
            return true;
        }
        try {
            MinecraftClient mc = MinecraftClient.getInstance();
            begin(mc);
            boolean drawn = core.onCrosshairRender(CANVAS);
            if (drawn) {
                GlStateManager.enableBlend();
                mc.getTextureManager().bindTexture(DrawableHelper.GUI_ICONS_TEXTURE);
            }
            return !drawn;
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return true;
        }
    }

    // ----- 38 overlays -----

    /** 38: false while pumpkin_hidden is on (the carved pumpkin's view mask is skipped). */
    public static boolean drawPumpkin(HengstCore core) {
        if (!active(OverlaysTweak.NUMBER, core)) {
            return true;
        }
        try {
            return !core.overlaysTweak().hidesPumpkin();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return true;
        }
    }

    /** 38: false while fire_hidden is on and the player resists fire. */
    public static boolean drawFire(HengstCore core) {
        if (!active(OverlaysTweak.NUMBER, core)) {
            return true;
        }
        try {
            ClientPlayerEntity p = MinecraftClient.getInstance().player;
            boolean resistant = p != null && p.hasStatusEffect(StatusEffect.FIRE_RESISTANCE);
            return !core.overlaysTweak().hidesFire(resistant);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return true;
        }
    }

    /** 38: the fire layers' vertical translation, lowered by fire_offset; the game's value while inactive. */
    public static float fireTranslateY(HengstCore core, float vanilla) {
        if (!active(OverlaysTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            return vanilla - core.overlaysTweak().fireOffset();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    private static void begin(MinecraftClient mc) {
        int scale = LegacyInput.guiScale(mc.width, mc.height, mc.options.guiScale, mc.forcesUnicodeFont());
        CANVAS.begin(mc.textRenderer, LegacyInput.guiSize(mc.width, scale), LegacyInput.guiSize(mc.height, scale));
    }

    private static int guiWidth(MinecraftClient mc) {
        int scale = LegacyInput.guiScale(mc.width, mc.height, mc.options.guiScale, mc.forcesUnicodeFont());
        return LegacyInput.guiSize(mc.width, scale);
    }
}
