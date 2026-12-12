package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.hud.modules.ComboModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.ReachModule;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyCombat;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.network.ClientPlayerInteractionManager;
import net.minecraft.entity.Entity;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.util.hit.BlockHitResult;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 12 and 13: the client's attacks. {@code ClientPlayerInteractionManager.attackEntity(PlayerEntity, Entity)} is the one
 * place the 1.8.9 client attacks an entity (left click on an entity); it sends the attack packet right after its head.
 * The class exists on the client only, so the integrated server never runs it. The reach is measured to the point the
 * crosshair hit ({@code MinecraftClient.result}, the attack's own target), from the player's eyes.
 */
@Mixin(ClientPlayerInteractionManager.class)
abstract class AttackMixin {
    @Inject(method = "attackEntity", at = @At("HEAD"), require = 1)
    private void hengst$attack(PlayerEntity player, Entity target, CallbackInfo ci) {
        if (!HengstLegacyMod.ENABLED || target == null) {
            return;
        }
        if (FeatureState.on(ComboModule.NUMBER)) {
            LegacyCombat.attack(HengstLegacyMod.core(), target.getEntityId());
        }
        if (FeatureState.on(ReachModule.NUMBER) && player != null) {
            BlockHitResult hit = MinecraftClient.getInstance().result;
            if (hit != null && hit.entity == target && hit.pos != null) {
                LegacyCombat.reach(HengstLegacyMod.core(), player.x, player.y + player.getEyeHeight(), player.z,
                        hit.pos.x, hit.pos.y, hit.pos.z);
            }
        }
    }
}
