package io.github.clemensjl.hengst.mod.legacy;

import com.mojang.blaze3d.platform.GlStateManager;
import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.DynamicImage;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.font.TextRenderer;
import net.minecraft.client.gui.DrawableHelper;
import net.minecraft.client.render.DiffuseLighting;
import net.minecraft.entity.effect.StatusEffect;
import net.minecraft.entity.effect.StatusEffectInstance;
import net.minecraft.item.ItemStack;
import net.minecraft.util.Identifier;

/**
 * The core's canvas over 1.8.9's fixed-function GUI drawing. One instance per call site, rebound with {@link #begin}
 * every frame: nothing is allocated here per frame.
 *
 * <p>GL state. Each call leaves the state that vanilla's own {@code DrawableHelper.fill} leaves behind and that the
 * HUD and screen code is written against: blending off, 2D texturing on, colour white (1, 1, 1, 1). In detail:
 * <ul>
 * <li>{@link #fill}: the alpha test is switched off around the fill, so faint fills (alpha 1 to 25) are drawn even
 * after a text call left it on, and switched on again afterwards, the state every text call leaves.
 * {@code DrawableHelper.fill} itself enables blending with {@code blendFuncSeparate(770, 771, 1, 0)}, disables
 * texturing, sets the colour to the fill colour and draws, then enables texturing and disables blending. The canvas
 * then resets the colour, which vanilla leaves tinted.</li>
 * <li>{@link #text}: enables blending with the same blend function (the font renderer does not, so alpha would only
 * be cut by the alpha test), draws through {@code TextRenderer.draw(String, float, float, int, boolean)}, which
 * enables the alpha test and sets the colour, then disables blending and resets the colour. The alpha test stays
 * on, as the font renderer leaves it.</li>
 * <li>Transforms push and pop the model-view matrix ({@code GlStateManager.pushMatrix/popMatrix}).</li>
 * </ul>
 * At the HUD hook, vanilla enables blending, sets the same blend function and disables the alpha test itself right
 * after the mod's draw (before the chat), so nothing of this leaks into the chat or the player list.
 *
 * <p>Alpha. ARGB colours; alpha is honoured through blending, with two limits of 1.8.9's fixed-function path for
 * text: the font renderer treats a text colour with alpha below 4 ({@code (color & 0xFC000000) == 0}) as fully
 * opaque, so such text is skipped here instead of drawn opaque; and it draws with the alpha test on
 * ({@code alphaFunc(GL_GREATER, 0.1)}), so text with alpha 25 or less is invisible. Fills honour every alpha above
 * 0; a fill with alpha 0 is skipped.
 */
public final class LegacyCanvas implements Canvas {
    private static final Identifier INVENTORY = new Identifier("textures/gui/container/inventory.png");

    private TextRenderer font;
    private boolean drewItem;
    private int width;
    private int height;

    /** Binds the canvas to this frame's font and scaled GUI size. */
    public void begin(TextRenderer font, int width, int height) {
        this.font = font;
        this.width = width;
        this.height = height;
    }

    @Override
    public int width() {
        return width;
    }

    @Override
    public int height() {
        return height;
    }

    @Override
    public int fontHeight() {
        return font.fontHeight;
    }

    @Override
    public int textWidth(String text) {
        return font.getStringWidth(text);
    }

    @Override
    public void fill(int x1, int y1, int x2, int y2, int argb) {
        if ((argb >>> 24) == 0) {
            return;
        }
        GlStateManager.disableAlphaTest();
        DrawableHelper.fill(x1, y1, x2, y2, argb);
        GlStateManager.enableAlphaTest();
        GlStateManager.color(1.0F, 1.0F, 1.0F, 1.0F);
    }

    @Override
    public void text(String text, int x, int y, int argb, boolean shadow) {
        if ((argb & 0xFC000000) == 0) {
            return;
        }
        GlStateManager.enableBlend();
        GlStateManager.blendFuncSeparate(770, 771, 1, 0);
        font.draw(text, (float) x, (float) y, argb, shadow);
        GlStateManager.disableBlend();
        GlStateManager.color(1.0F, 1.0F, 1.0F, 1.0F);
    }

    @Override
    public void pushTransform(float translateX, float translateY, float scale) {
        GlStateManager.pushMatrix();
        GlStateManager.translate(translateX, translateY, 0.0F);
        GlStateManager.scale(scale, scale, 1.0F);
    }

    @Override
    public void popTransform() {
        GlStateManager.popMatrix();
    }

    /**
     * As the hotbar draws a slot ({@code ItemRenderer.renderInGuiWithOverrides} under the GUI lighting), without count
     * and durability bar. A block item is a 3D model whose faces need the depth test, so it is on for the item and off
     * again afterwards, the state of the HUD pass. The renderer leaves blending on and the alpha test off; both are
     * put back to what the other calls leave (blending off, alpha test on), with the colour reset.
     *
     * <p>The item writes depth at z 150, as the hotbar items do: {@link #endPass} reports it, and the HUD hook then
     * clears the depth buffer so that the chat and the player list drawn later are not hidden behind it.
     */
    @Override
    public void item(Object stack, int x, int y) {
        GlStateManager.enableDepthTest();
        GlStateManager.enableRescaleNormal();
        DiffuseLighting.enable();
        MinecraftClient.getInstance().getItemRenderer().renderInGuiWithOverrides((ItemStack) stack, x, y);
        DiffuseLighting.disable();
        GlStateManager.disableRescaleNormal();
        GlStateManager.disableDepthTest();
        GlStateManager.disableBlend();
        GlStateManager.enableAlphaTest();
        GlStateManager.color(1.0F, 1.0F, 1.0F, 1.0F);
        drewItem = true;
    }

    /**
     * The icon cell the inventory screen draws for the effect, from {@code textures/gui/container/inventory.png}, with
     * blending for its transparent border; blending off and the colour reset afterwards. Nothing for an effect without
     * icon.
     */
    @Override
    public void effectIcon(Object effect, int x, int y) {
        StatusEffect type = LegacyItems.type((StatusEffectInstance) effect);
        if (type == null || !type.hasIcon()) {
            return;
        }
        int level = type.getIconLevel();
        GlStateManager.enableBlend();
        GlStateManager.blendFuncSeparate(770, 771, 1, 0);
        GlStateManager.color(1.0F, 1.0F, 1.0F, 1.0F);
        MinecraftClient.getInstance().getTextureManager().bindTexture(INVENTORY);
        DrawableHelper.drawTexture(x, y, iconU(level), iconV(level), EFFECT_ICON_SIZE, EFFECT_ICON_SIZE, 256.0F,
                256.0F);
        GlStateManager.disableBlend();
    }

    /**
     * M8: the whole texture scaled into the rectangle, opaque, bound by its own GL id ({@code GlStateManager.bindTexture}
     * keeps the state cache right). Nothing for a closed or foreign image. Leaves the colour white.
     */
    @Override
    public void image(DynamicImage image, int x, int y, int w, int h) {
        if (!(image instanceof LegacyImage)) {
            return;
        }
        int id = ((LegacyImage) image).glId();
        if (id < 0) {
            return;
        }
        int tw = image.width();
        int th = image.height();
        GlStateManager.color(1.0F, 1.0F, 1.0F, 1.0F);
        GlStateManager.bindTexture(id);
        DrawableHelper.drawTexture(x, y, 0.0F, 0.0F, tw, th, w, h, tw, th);
    }

    /** Column of an effect's icon in the inventory texture: eight per row, 18 pixels apart. */
    static int iconU(int iconLevel) {
        return iconLevel % 8 * 18;
    }

    /** Row of an effect's icon in the inventory texture, from y 198. */
    static int iconV(int iconLevel) {
        return 198 + iconLevel / 8 * 18;
    }

    /** True if an item was drawn since the last call: the depth buffer then holds the item's depth. */
    boolean endPass() {
        boolean drew = drewItem;
        drewItem = false;
        return drew;
    }
}
