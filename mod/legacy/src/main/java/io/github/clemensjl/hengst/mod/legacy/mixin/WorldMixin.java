package io.github.clemensjl.hengst.mod.legacy.mixin;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyWorld;
import net.minecraft.world.World;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;

/**
 * 33 time and 34 weather, 1.8.9, on the client world only ({@code isClient}; the integrated server's world stays the
 * server's): the sky angle (sky, sun, light, stars) reads the time of day from the level properties
 * ({@code World.getSkyAngle(F)}, verified with javap); rain and thunder are the gradients every rain, sky and fog path
 * reads. The server's time and weather are untouched.
 */
@Mixin(World.class)
abstract class WorldMixin {
    @Shadow
    @Final
    public boolean isClient;

    @ModifyExpressionValue(method = "getSkyAngle(F)F", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/world/level/LevelProperties;getTimeOfDay()J"), require = 1)
    private long hengst$time(long vanilla) {
        return HengstLegacyMod.ENABLED && isClient ? LegacyWorld.dayTime(HengstLegacyMod.core(), vanilla) : vanilla;
    }

    @ModifyReturnValue(method = "getRainGradient(F)F", at = @At("RETURN"), require = 1)
    private float hengst$rain(float vanilla) {
        return HengstLegacyMod.ENABLED && isClient ? LegacyWorld.rain(HengstLegacyMod.core(), vanilla) : vanilla;
    }

    @ModifyReturnValue(method = "getThunderGradient(F)F", at = @At("RETURN"), require = 1)
    private float hengst$thunder(float vanilla) {
        return HengstLegacyMod.ENABLED && isClient ? LegacyWorld.thunder(HengstLegacyMod.core(), vanilla) : vanilla;
    }
}
