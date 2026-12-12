package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyWorld;
import net.minecraft.client.particle.ItemPickupParticle;
import net.minecraft.client.particle.Particle;
import net.minecraft.client.particle.ParticleManager;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 32 particles, 1.8.9 ({@code ParticleManager.addParticle(Particle)}, verified with javap): every particle the client
 * spawns passes here (effects, block breaking and cracking, the item pickup animation); the core keeps only its share.
 * The pickup animation is not an effect and always stays. Only damps or switches off, never adds.
 */
@Mixin(ParticleManager.class)
abstract class ParticleManagerMixin {
    @Inject(method = "addParticle(Lnet/minecraft/client/particle/Particle;)V", at = @At("HEAD"), cancellable = true,
            require = 1)
    private void hengst$damp(Particle particle, CallbackInfo ci) {
        if (HengstLegacyMod.ENABLED
                && !LegacyWorld.keepParticle(HengstLegacyMod.core(), particle instanceof ItemPickupParticle)) {
            ci.cancel();
        }
    }
}
