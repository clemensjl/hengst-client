package io.github.clemensjl.hengst.mod.legacy.mixin;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.sugar.Local;
import io.github.clemensjl.hengst.mod.common.chat.NametagTweak;
import io.github.clemensjl.hengst.mod.common.chat.NickHiderTweak;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyChat;
import net.minecraft.client.render.entity.LivingEntityRenderer;
import net.minecraft.entity.LivingEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * 35 own nametag and 47 nick on it, 1.8.9. Read in the mapped 1.8.9 classes (javap): {@code
 * LivingEntityRenderer.method_10256(LivingEntity, DDD)} draws an entity's name label if {@code hasLabel(LivingEntity)}
 * says so; {@code hasLabel} returns false for the camera entity ({@code EntityRenderDispatcher.field_11098}), so the
 * own player never has one. The label text is {@code getName().asFormattedString()}, the only such call in the method;
 * players draw through the same method (the score line under the name comes from the player renderer and is left
 * alone). Only a false {@code hasLabel} for the own player can become true; only the own player's text changes.
 */
@Mixin(LivingEntityRenderer.class)
abstract class LivingEntityRendererMixin {
    @Inject(method = "hasLabel(Lnet/minecraft/entity/LivingEntity;)Z", at = @At("RETURN"), cancellable = true,
            require = 1)
    private void hengst$ownName(LivingEntity entity, CallbackInfoReturnable<Boolean> cir) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(NametagTweak.NUMBER) || cir.getReturnValueZ()) {
            return;
        }
        if (LegacyChat.onHasLabel(entity)) {
            cir.setReturnValue(true);
        }
    }

    @ModifyExpressionValue(method = "method_10256(Lnet/minecraft/entity/LivingEntity;DDD)V", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/text/Text;asFormattedString()Ljava/lang/String;"), require = 1, allow = 1)
    private String hengst$nick(String shown, @Local(argsOnly = true) LivingEntity entity) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(NickHiderTweak.NUMBER)) {
            return shown;
        }
        return LegacyChat.onLabel(entity, shown);
    }
}
