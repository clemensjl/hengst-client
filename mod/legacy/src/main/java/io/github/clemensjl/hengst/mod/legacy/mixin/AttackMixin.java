package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.hud.modules.ComboModule;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyCombat;
import net.minecraft.client.network.ClientPlayerInteractionManager;
import net.minecraft.entity.Entity;
import net.minecraft.entity.player.PlayerEntity;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 12: the client's attacks. {@code ClientPlayerInteractionManager.attackEntity(PlayerEntity, Entity)} is the one place
 * the 1.8.9 client attacks an entity (left click on an entity); it sends the attack packet right after its head. The
 * class exists on the client only, so the integrated server never runs it.
 */
@Mixin(ClientPlayerInteractionManager.class)
abstract class AttackMixin {
    @Inject(method = "attackEntity", at = @At("HEAD"), require = 1)
    private void hengst$attack(PlayerEntity player, Entity target, CallbackInfo ci) {
        if (!HengstLegacyMod.ENABLED || !FeatureState.on(ComboModule.NUMBER) || target == null) {
            return;
        }
        LegacyCombat.attack(HengstLegacyMod.core(), target.getEntityId());
    }
}
