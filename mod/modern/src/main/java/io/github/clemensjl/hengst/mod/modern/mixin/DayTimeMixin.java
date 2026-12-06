package io.github.clemensjl.hengst.mod.modern.mixin;

import com.llamalad7.mixinextras.injector.ModifyExpressionValue;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernWorld;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
//? if >=26.1 {
import net.minecraft.client.ClientClockManager;
import net.minecraft.core.Holder;
import net.minecraft.world.clock.ClockManager;
import net.minecraft.world.clock.WorldClock;
import net.minecraft.world.clock.WorldClocks;
import net.minecraft.world.timeline.AttributeTrackSampler;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Shadow;
//?} else {
/*import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.world.level.Level;
*///?}

/**
 * 33 time, client only: where the sky, sun, moon and light read the day time.
 * <ul>
 * <li>26.3: time lives in world clocks; the timeline tracks (sky colour, sun angle, light) sample
 * {@code ClockManager.getInstance(clock).totalTicks()} in {@code AttributeTrackSampler.applyTimeBased} (javap). Only the
 * overworld clock of the client's clock manager answers the tweak; the End's clock and the server's samplers keep
 * theirs.</li>
 * <li>1.21.11: the environment attributes sample {@code level::getDayTime} (EnvironmentAttributeSystem); only a
 * {@code ClientLevel} answers the tweak, the integrated server's levels share the class.</li>
 * </ul>
 */
//? if >=26.1 {
@Mixin(AttributeTrackSampler.class)
//?} else {
/*@Mixin(Level.class)
*///?}
abstract class DayTimeMixin {
    //? if >=26.1 {
    @Shadow @Final private Holder<WorldClock> clock;
    @Shadow @Final private ClockManager clockManager;

    @ModifyExpressionValue(method = "applyTimeBased", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/world/clock/ClockInstance;totalTicks()J"), require = 1)
    private long hengst$dayTime(long vanilla) {
        if (!HengstModernMod.ENABLED || !(clockManager instanceof ClientClockManager)
                || !clock.is(WorldClocks.OVERWORLD)) {
            return vanilla;
        }
        return ModernWorld.dayTime(HengstModernMod.core(), vanilla);
    }
    //?} else {
    /*@ModifyReturnValue(method = "getDayTime", at = @At("RETURN"), require = 1)
    private long hengst$dayTime(long vanilla) {
        if (!HengstModernMod.ENABLED || !((Object) this instanceof ClientLevel)) {
            return vanilla;
        }
        return ModernWorld.dayTime(HengstModernMod.core(), vanilla);
    }
    *///?}
}
