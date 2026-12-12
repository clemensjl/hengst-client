package io.github.clemensjl.hengst.mod.modern;

import io.github.clemensjl.hengst.mod.common.HengstCore;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.BossBarTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.CrosshairTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.OverlaysTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.SaturationTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.ScoreboardTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.TabPingTweak;
import net.fabricmc.fabric.api.client.rendering.v1.hud.HudElement;
import net.fabricmc.fabric.api.client.rendering.v1.hud.HudElementRegistry;
import net.fabricmc.fabric.api.client.rendering.v1.hud.VanillaHudElements;
import net.minecraft.client.DeltaTracker;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
//? if >=26.1 {
import net.minecraft.client.gui.GuiGraphicsExtractor;
//?} else {
/*import net.minecraft.client.gui.GuiGraphics;
*///?}
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.resources.Identifier;
import net.minecraft.world.effect.MobEffects;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.ShieldItem;
import org.joml.Matrix3x2fStack;

/**
 * The adapter side of the six vanilla tweaks of M2 (17 scoreboard, 18 boss bar, 19 player list ping, 20 saturation,
 * 26 crosshair, 38 overlays): the Fabric HUD elements that wrap the game's own, and the answers the mixins ask for.
 *
 * <p>Every entry checks {@link HengstModernMod#ENABLED} and {@link FeatureState#on} first and answers with the game's own
 * behaviour while either is false (and without a core), so a tweak that is off, unsupported or locked on this server
 * costs one field read and one volatile read and changes nothing. A failure is a hook failure (logged once, a linkage
 * error switches the mod off) and also answers with the game's behaviour. Client (render) thread only; nothing here
 * allocates per frame except the game's own text drawing.
 */
public final class ModernTweaks {
    /** The saturation display, attached after the game's food bar. */
    public static final Identifier SATURATION_ID = Identifier.fromNamespaceAndPath("hengst", "saturation");
    /** The game's crosshair sprite ({@code Gui/Hud.CROSSHAIR_SPRITE}, private there). */
    static final Identifier CROSSHAIR_SPRITE = Identifier.withDefaultNamespace("hud/crosshair");
    /**
     * The carved pumpkin's camera overlay as the game draws it: {@code Items.CARVED_PUMPKIN} sets
     * {@code misc/pumpkinblur}, the camera overlay code turns it into {@code textures/misc/pumpkinblur.png}.
     */
    static final Identifier PUMPKIN_OVERLAY = Identifier.withDefaultNamespace("textures/misc/pumpkinblur.png");

    private static final ModernCanvas CANVAS = new ModernCanvas();

    // Text widths of the ping numbers, per shown value, for the font they were measured with (Font.width allocates).
    // Index 0 is "?", MAX + 1 is "9999+".
    private static int[] pingWidths;
    private static Font pingFont;

    private ModernTweaks() {}

    /** Inside HengstModernMod's hook registration: the HUD element wrappers of 17, 18 and 20. */
    static void register() {
        HudElementRegistry.replaceElement(VanillaHudElements.SCOREBOARD, ModernTweaks::scoreboard);
        HudElementRegistry.replaceElement(VanillaHudElements.BOSS_BAR, ModernTweaks::bossBar);
        HudElementRegistry.attachElementAfter(VanillaHudElements.FOOD_BAR, SATURATION_ID,
                (graphics, delta) -> saturation(HengstModernMod.core(), graphics));
    }

    /** True while the mod runs, the tweak is active and a core exists: one field and one volatile read. */
    static boolean active(int number, HengstCore core) {
        return HengstModernMod.ENABLED && FeatureState.on(number) && core != null;
    }

    private static void failed(Throwable e) {
        HengstModernMod.onHookFailure(HengstModernMod.SITE_TWEAKS, e);
    }

    // ----- 17 scoreboard, 18 boss bar: the game's element inside a transform -----

    /** 17: the game's sidebar, scaled about the right edge and the middle of the screen, moved by offset_y. */
    static HudElement scoreboard(HudElement vanilla) {
        return (graphics, delta) -> drawScoreboard(HengstModernMod.core(), vanilla, graphics, delta);
    }

    //? if >=26.1 {
    static void drawScoreboard(HengstCore core, HudElement vanilla, GuiGraphicsExtractor graphics, DeltaTracker delta) {
    //?} else {
    /*static void drawScoreboard(HengstCore core, HudElement vanilla, GuiGraphics graphics, DeltaTracker delta) {
    *///?}
        if (!active(ScoreboardTweak.NUMBER, core)) {
            drawVanilla(vanilla, graphics, delta);
            return;
        }
        float tx;
        float ty;
        float scale;
        try {
            ScoreboardTweak t = core.scoreboardTweak();
            tx = t.translateX(graphics.guiWidth());
            ty = t.translateY(graphics.guiHeight());
            scale = t.scale();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            drawVanilla(vanilla, graphics, delta);
            return;
        }
        drawTransformed(vanilla, graphics, delta, tx, ty, scale);
    }

    /** 18: the game's boss bars, scaled about the top centre and moved down by offset_y, or skipped while hidden. */
    static HudElement bossBar(HudElement vanilla) {
        return (graphics, delta) -> drawBossBar(HengstModernMod.core(), vanilla, graphics, delta);
    }

    //? if >=26.1 {
    static void drawBossBar(HengstCore core, HudElement vanilla, GuiGraphicsExtractor graphics, DeltaTracker delta) {
    //?} else {
    /*static void drawBossBar(HengstCore core, HudElement vanilla, GuiGraphics graphics, DeltaTracker delta) {
    *///?}
        if (!active(BossBarTweak.NUMBER, core)) {
            drawVanilla(vanilla, graphics, delta);
            return;
        }
        float tx;
        float ty;
        float scale;
        try {
            BossBarTweak t = core.bossBarTweak();
            if (t.hidden()) {
                return;
            }
            tx = t.translateX(graphics.guiWidth());
            ty = t.translateY();
            scale = t.scale();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            drawVanilla(vanilla, graphics, delta);
            return;
        }
        drawTransformed(vanilla, graphics, delta, tx, ty, scale);
    }

    /** {@code x' = tx + scale * x}: the game's element in a pushed GUI matrix, popped also if the element throws. */
    //? if >=26.1 {
    private static void drawTransformed(HudElement vanilla, GuiGraphicsExtractor graphics, DeltaTracker delta,
            float tx, float ty, float scale) {
    //?} else {
    /*private static void drawTransformed(HudElement vanilla, GuiGraphics graphics, DeltaTracker delta,
            float tx, float ty, float scale) {
    *///?}
        Matrix3x2fStack pose = graphics.pose();
        pose.pushMatrix();
        pose.translate(tx, ty);
        pose.scale(scale);
        try {
            drawVanilla(vanilla, graphics, delta);
        } finally {
            pose.popMatrix();
        }
    }

    //? if >=26.1 {
    private static void drawVanilla(HudElement vanilla, GuiGraphicsExtractor graphics, DeltaTracker delta) {
        vanilla.extractRenderState(graphics, delta);
    }
    //?} else {
    /*private static void drawVanilla(HudElement vanilla, GuiGraphics graphics, DeltaTracker delta) {
        vanilla.render(graphics, delta);
    }
    *///?}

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

    /** 17, from the sidebar's score text: false while hide_numbers is on. */
    public static boolean drawScoreText(HengstCore core) {
        if (!active(ScoreboardTweak.NUMBER, core)) {
            return true;
        }
        try {
            return !core.scoreboardTweak().hidesNumbers();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return true;
        }
    }

    // ----- 19 player list ping -----

    /**
     * 19, from the head of the game's ping icon method: draws the latency as a number, right-aligned to the icon's
     * right edge ({@code x + slotWidth - 1}), and returns true so the icon is skipped; false (icon drawn) while inactive.
     */
    //? if >=26.1 {
    public static boolean drawPingNumber(HengstCore core, GuiGraphicsExtractor graphics, int slotWidth, int x, int y,
            int latency) {
    //?} else {
    /*public static boolean drawPingNumber(HengstCore core, GuiGraphics graphics, int slotWidth, int x, int y,
            int latency) {
    *///?}
        if (!active(TabPingTweak.NUMBER, core)) {
            return false;
        }
        try {
            TabPingTweak t = core.tabPingTweak();
            CANVAS.begin(graphics);
            String text = t.text(latency);
            int right = x + slotWidth - 1;
            CANVAS.text(text, right - pingWidth(t, latency), y, t.colour(latency), true);
            return true;
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return false;
        }
    }

    /**
     * 19, from the player list's slot width: the game reserves 13 pixels per slot for the 10 pixel icon and its gaps;
     * while the numbers are shown the column grows by what the widest text ("9999+") needs beyond the icon.
     */
    public static int pingColumn(HengstCore core, int vanilla) {
        if (!active(TabPingTweak.NUMBER, core)) {
            return vanilla;
        }
        try {
            TabPingTweak t = core.tabPingTweak();
            return vanilla + Math.max(0, pingWidth(t, TabPingTweak.MAX + 1) - 10);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return vanilla;
        }
    }

    /** The text width of a latency's number, measured once per value and font (the game's measuring allocates). */
    private static int pingWidth(TabPingTweak t, int latency) {
        Font font = Minecraft.getInstance().font;
        int[] widths = pingWidths;
        if (widths == null || font != pingFont) {
            widths = new int[TabPingTweak.MAX + 2];
            pingWidths = widths;
            pingFont = font;
        }
        int i = latency <= 0 ? 0 : Math.min(latency, TabPingTweak.MAX + 1);
        int w = widths[i];
        if (w == 0) {
            w = font.width(t.text(latency));
            widths[i] = w;
        }
        return w;
    }

    // ----- 20 saturation -----

    /** 20, the element after the game's food bar: the core draws next to the bar. Nothing while inactive. */
    //? if >=26.1 {
    static void saturation(HengstCore core, GuiGraphicsExtractor graphics) {
    //?} else {
    /*static void saturation(HengstCore core, GuiGraphics graphics) {
    *///?}
        if (!active(SaturationTweak.NUMBER, core)) {
            return;
        }
        try {
            CANVAS.begin(graphics);
            core.onSaturationRender(CANVAS);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
        }
    }

    // ----- 26 crosshair -----

    /**
     * 26, from each sprite the game's crosshair method draws: for the crosshair sprite itself the core draws its own
     * and the game's is skipped (false). The attack indicator below it is drawn as before. True while inactive.
     */
    //? if >=26.1 {
    public static boolean drawVanillaCrosshair(HengstCore core, GuiGraphicsExtractor graphics, Identifier sprite) {
    //?} else {
    /*public static boolean drawVanillaCrosshair(HengstCore core, GuiGraphics graphics, Identifier sprite) {
    *///?}
        if (!active(CrosshairTweak.NUMBER, core) || !CROSSHAIR_SPRITE.equals(sprite)) {
            return true;
        }
        try {
            CANVAS.begin(graphics);
            return !core.onCrosshairRender(CANVAS);
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return true;
        }
    }

    // ----- 38 overlays -----

    /** 38, from each full-screen camera overlay: false for the carved pumpkin's while pumpkin_hidden is on. */
    public static boolean drawCameraOverlay(HengstCore core, Identifier texture) {
        if (!active(OverlaysTweak.NUMBER, core) || !PUMPKIN_OVERLAY.equals(texture)) {
            return true;
        }
        try {
            return !core.overlaysTweak().hidesPumpkin();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return true;
        }
    }

    /** 38, from the burning player's screen fire: false while fire_hidden is on and the player resists fire. */
    public static boolean drawFire(HengstCore core) {
        if (!active(OverlaysTweak.NUMBER, core)) {
            return true;
        }
        try {
            return !core.overlaysTweak().hidesFire(fireResistant());
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return true;
        }
    }

    /** 38: how far the screen fire moves down, in units of its quad; 0 while inactive. */
    public static float fireOffset(HengstCore core) {
        if (!active(OverlaysTweak.NUMBER, core)) {
            return 0f;
        }
        try {
            return core.overlaysTweak().fireOffset();
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return 0f;
        }
    }

    /** 38: how far a shield in the first-person hand moves down, in the hand's units; 0 for other items and inactive. */
    public static float shieldOffset(HengstCore core, ItemStack stack) {
        if (!active(OverlaysTweak.NUMBER, core)) {
            return 0f;
        }
        try {
            return stack.getItem() instanceof ShieldItem ? core.overlaysTweak().shieldOffset() : 0f;
        } catch (RuntimeException | LinkageError e) {
            failed(e);
            return 0f;
        }
    }

    /** The local player has the fire resistance effect (a map lookup). */
    private static boolean fireResistant() {
        LocalPlayer p = Minecraft.getInstance().player;
        return p != null && p.hasEffect(MobEffects.FIRE_RESISTANCE);
    }
}
