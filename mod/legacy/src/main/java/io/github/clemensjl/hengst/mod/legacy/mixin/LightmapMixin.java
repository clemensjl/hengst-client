package io.github.clemensjl.hengst.mod.legacy.mixin;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyWorld;
import net.minecraft.client.render.GameRenderer;
import net.minecraft.entity.LivingEntity;
import net.minecraft.entity.effect.StatusEffect;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Redirect;

/**
 * 25 fullbright, 1.8.9 ({@code GameRenderer.updateLightmap(F)}, verified with javap): the lightmap mixes in night
 * vision when the player has the effect; fullbright makes that check true and sets the strength. The game's strength
 * method reads the effect instance, which is missing without the potion, so it is only asked when the effect is there.
 */
@Mixin(GameRenderer.class)
abstract class LightmapMixin {
    @Shadow
    private float getNightVisionStrength(LivingEntity entity, float tickDelta) {
        throw new AssertionError();
    }

    @ModifyExpressionValue(method = "updateLightmap(F)V", at = @At(value = "INVOKE", target =
            "Lnet/minecraft/entity/player/ClientPlayerEntity;hasStatusEffect(Lnet/minecraft/entity/effect/StatusEffect;)Z"),
            require = 1)
    private boolean hengst$nightVisionOn(boolean vanilla) {
        return HengstLegacyMod.ENABLED ? LegacyWorld.nightVisionOn(HengstLegacyMod.core(), vanilla) : vanilla;
    }

    @Redirect(method = "updateLightmap(F)V", at = @At(value = "INVOKE", target =
            "Lnet/minecraft/client/render/GameRenderer;getNightVisionStrength(Lnet/minecraft/entity/LivingEntity;F)F"),
            require = 1)
    private float hengst$nightVision(GameRenderer self, LivingEntity entity, float tickDelta) {
        float game = entity.hasStatusEffect(StatusEffect.NIGHTVISION) ? getNightVisionStrength(entity, tickDelta) : 0f;
        return HengstLegacyMod.ENABLED ? LegacyWorld.nightVision(HengstLegacyMod.core(), game) : game;
    }
}
