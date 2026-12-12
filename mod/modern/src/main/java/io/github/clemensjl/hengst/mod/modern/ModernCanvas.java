package io.github.clemensjl.hengst.mod.modern;

import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.DynamicImage;
import java.util.IdentityHashMap;
import java.util.Map;
import net.minecraft.client.Minecraft;
import net.minecraft.client.gui.Font;
//? if >=26.1 {
import net.minecraft.client.gui.GuiGraphicsExtractor;
import net.minecraft.client.gui.Hud;
//?} else {
/*import net.minecraft.client.gui.Gui;
import net.minecraft.client.gui.GuiGraphics;
*///?}
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.core.Holder;
import net.minecraft.resources.Identifier;
import net.minecraft.world.effect.MobEffect;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.item.ItemStack;
import org.joml.Matrix3x2fStack;

/**
 * The core's canvas over the game's GUI draw context. One instance per call site, rebound with {@link #begin} every
 * frame: nothing is allocated here per frame.
 */
public final class ModernCanvas implements Canvas {
    //? if >=26.1 {
    private GuiGraphicsExtractor g;
    //?} else {
    /*private GuiGraphics g;
    *///?}
    private Font font;
    /**
     * The game builds an effect's sprite name anew on every call (Optional chain, new identifier): built once per
     * effect type here and looked up by holder identity afterwards (the effect registry is built in, its holders live
     * as long as the game). Bounded by the number of effect types.
     */
    private final Map<Holder<MobEffect>, Identifier> sprites = new IdentityHashMap<>();

    /** Binds the canvas to this frame's draw context. */
    //? if >=26.1 {
    public void begin(GuiGraphicsExtractor graphics) {
    //?} else {
    /*public void begin(GuiGraphics graphics) {
    *///?}
        this.g = graphics;
        this.font = Minecraft.getInstance().font;
    }

    @Override
    public int width() {
        return g.guiWidth();
    }

    @Override
    public int height() {
        return g.guiHeight();
    }

    @Override
    public int fontHeight() {
        return font.lineHeight;
    }

    @Override
    public int textWidth(String text) {
        return font.width(text);
    }

    @Override
    public void fill(int x1, int y1, int x2, int y2, int argb) {
        g.fill(x1, y1, x2, y2, argb);
    }

    @Override
    public void text(String text, int x, int y, int argb, boolean shadow) {
        //? if >=26.1 {
        g.text(font, text, x, y, argb, shadow);
        //?} else {
        /*g.drawString(font, text, x, y, argb, shadow);
        *///?}
    }

    @Override
    public void pushTransform(float translateX, float translateY, float scale) {
        Matrix3x2fStack pose = g.pose();
        pose.pushMatrix();
        pose.translate(translateX, translateY);
        pose.scale(scale);
    }

    @Override
    public void popTransform() {
        g.pose().popMatrix();
    }

    /** As the hotbar draws a slot, without count and durability bar. */
    @Override
    public void item(Object stack, int x, int y) {
        //? if >=26.1 {
        g.item((ItemStack) stack, x, y);
        //?} else {
        /*g.renderItem((ItemStack) stack, x, y);
        *///?}
    }

    /** The sprite the game's own effect display draws (18 x 18 inside its 24 x 24 background), at full opacity. */
    @Override
    public void effectIcon(Object effect, int x, int y) {
        g.blitSprite(RenderPipelines.GUI_TEXTURED, sprite(((MobEffectInstance) effect).getEffect()), x, y,
                EFFECT_ICON_SIZE, EFFECT_ICON_SIZE);
    }

    /** M8: the whole texture scaled into the rectangle; nothing for a released or foreign image. */
    @Override
    public void image(DynamicImage image, int x, int y, int w, int h) {
        if (image instanceof ModernImage && ((ModernImage) image).open()) {
            int tw = image.width();
            int th = image.height();
            g.blit(RenderPipelines.GUI_TEXTURED, ((ModernImage) image).id(), x, y, 0f, 0f, w, h, tw, th, tw, th);
        }
    }

    private Identifier sprite(Holder<MobEffect> effect) {
        Identifier id = sprites.get(effect);
        if (id == null) {
            //? if >=26.1 {
            id = Hud.getMobEffectSprite(effect);
            //?} else {
            /*id = Gui.getMobEffectSprite(effect);
            *///?}
            sprites.put(effect, id);
        }
        return id;
    }
}
