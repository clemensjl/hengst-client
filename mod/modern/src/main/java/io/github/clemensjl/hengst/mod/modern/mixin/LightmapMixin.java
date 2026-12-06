package io.github.clemensjl.hengst.mod.modern.mixin;

import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernWorld;
//? if >=26.1 {
import net.minecraft.client.renderer.Lightmap;
//?} else {
/*import net.minecraft.client.renderer.LightTexture;
*///?}
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;

/**
 * 25 fullbright: the lightmap shader gets its night vision factor as a float of the uniform block the game fills with
 * {@code Std140Builder.putFloat}. 26.3 {@code Lightmap.render}: the third float (sky factor, block factor, night vision);
 * 1.21.11 {@code LightTexture.updateLightTexture}: the fourth (ambient, sky factor, block factor, night vision). Both
 * read with javap; the lightmap is rebuilt once per tick, so this runs 20 times a second, not per frame.
 */
//? if >=26.1 {
@Mixin(Lightmap.class)
//?} else {
/*@Mixin(LightTexture.class)
*///?}
abstract class LightmapMixin {
    //? if >=26.1 {
    private static final String METHOD = "render";
    private static final int ORDINAL = 2;
    //?} else {
    /*private static final String METHOD = "updateLightTexture";
    private static final int ORDINAL = 3;
    *///?}

    @ModifyArg(method = METHOD, at = @At(value = "INVOKE",
            target = "Lcom/mojang/blaze3d/buffers/Std140Builder;putFloat(F)Lcom/mojang/blaze3d/buffers/Std140Builder;",
            ordinal = ORDINAL), require = 1)
    private float hengst$nightVision(float vanilla) {
        if (!HengstModernMod.ENABLED) {
            return vanilla;
        }
        return ModernWorld.nightVision(HengstModernMod.core(), vanilla);
    }
}
