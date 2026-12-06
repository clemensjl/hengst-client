package io.github.clemensjl.hengst.mod.modern.mixin;

import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernWorld;
import net.minecraft.client.particle.ItemPickupParticle;
import net.minecraft.client.particle.Particle;
import net.minecraft.client.particle.ParticleEngine;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 32 particles: {@code ParticleEngine.add(Particle)} is where every new particle enters the engine (from
 * {@code createParticle}, the block break and crack effects of ClientLevel and the firework starter); a dropped
 * particle is never queued, so the engine's per-group limits stay correct. The item pickup animation is kept. Both
 * versions, read in the mapped sources and with javap.
 */
@Mixin(ParticleEngine.class)
abstract class ParticleEngineMixin {
    @Inject(method = "add", at = @At("HEAD"), cancellable = true, require = 1)
    private void hengst$damp(Particle particle, CallbackInfo ci) {
        if (HengstModernMod.ENABLED
                && !ModernWorld.keepParticle(HengstModernMod.core(), particle instanceof ItemPickupParticle)) {
            ci.cancel();
        }
    }
}
