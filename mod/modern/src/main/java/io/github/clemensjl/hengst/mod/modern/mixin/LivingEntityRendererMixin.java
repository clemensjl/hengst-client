package io.github.clemensjl.hengst.mod.modern.mixin;

import io.github.clemensjl.hengst.mod.common.chat.NametagTweak;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernChat;
import net.minecraft.client.renderer.entity.LivingEntityRenderer;
import net.minecraft.world.entity.LivingEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfoReturnable;

/**
 * 35: the own nametag in third person. Read in the mapped classes of both nodes: {@code
 * LivingEntityRenderer.shouldShowName(LivingEntity, double)} returns false for the camera entity
 * ({@code Minecraft.getCameraEntity()}); the player renderer ({@code AvatarRenderer}) calls it first and adds its own
 * conditions. Only a false answer for the own player can become true; every other entity keeps the game's answer.
 * While the tweak is off the handler returns after a field and a volatile read.
 */
@Mixin(LivingEntityRenderer.class)
abstract class LivingEntityRendererMixin {
    @Inject(method = "shouldShowName(Lnet/minecraft/world/entity/LivingEntity;D)Z", at = @At("RETURN"),
            cancellable = true, require = 1)
    private void hengst$ownName(LivingEntity entity, double distance, CallbackInfoReturnable<Boolean> cir) {
        if (!HengstModernMod.ENABLED || !FeatureState.on(NametagTweak.NUMBER) || cir.getReturnValueZ()) {
            return;
        }
        if (ModernChat.onShouldShowName(entity)) {
            cir.setReturnValue(true);
        }
    }
}
