package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.HitColorTweak;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyCombat;
import net.minecraft.client.render.entity.LivingEntityRenderer;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;

/**
 * 27: the hurt tint. Read in the mapped 1.8.9 sources: {@code LivingEntityRenderer.method_10252} sets up the texture
 * environment that tints a living entity; while it is hurt or dying it puts {@code 1, 0, 0, 0.3} (red, green, blue,
 * blend factor) into its colour buffer, the method's first four {@code FloatBuffer.put(F)} calls (the other branch, an
 * entity's own overlay colour such as a creeper's flash, follows with ordinals 4 to 7 and stays as it is).
 *
 * <p>While the tweak is off each handler returns after one field and one volatile read.
 */
@Mixin(LivingEntityRenderer.class)
abstract class HurtTintMixin {
    private static final String PUT = "Ljava/nio/FloatBuffer;put(F)Ljava/nio/FloatBuffer;";

    @ModifyArg(method = "method_10252", at = @At(value = "INVOKE", target = PUT, ordinal = 0), require = 1)
    private float hengst$red(float vanilla) {
        return tint(0, vanilla);
    }

    @ModifyArg(method = "method_10252", at = @At(value = "INVOKE", target = PUT, ordinal = 1), require = 1)
    private float hengst$green(float vanilla) {
        return tint(1, vanilla);
    }

    @ModifyArg(method = "method_10252", at = @At(value = "INVOKE", target = PUT, ordinal = 2), require = 1)
    private float hengst$blue(float vanilla) {
        return tint(2, vanilla);
    }

    @ModifyArg(method = "method_10252", at = @At(value = "INVOKE", target = PUT, ordinal = 3), require = 1)
    private float hengst$alpha(float vanilla) {
        return tint(3, vanilla);
    }

    private static float tint(int index, float vanilla) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(HitColorTweak.NUMBER)) {
            return vanilla;
        }
        return LegacyCombat.hurtTint(HengstLegacyMod.core(), index, vanilla);
    }
}
