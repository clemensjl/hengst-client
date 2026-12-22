package io.github.clemensjl.hengst.mod.modern.mixin;

import com.llamalad7.mixinextras.injector.ModifyReturnValue;
import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernWorld;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.world.level.Level;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;

/**
 * 34 weather, client only: {@code Level.getRainLevel(F)F} and {@code getThunderLevel(F)F} feed the weather renderer,
 * the sky, the fog and the rain sounds. Only a {@link ClientLevel} answers the tweak; the integrated server's levels
 * share the class and keep the server's weather. Both versions.
 */
@Mixin(Level.class)
abstract class LevelMixin {
    @ModifyReturnValue(method = "getRainLevel", at = @At("RETURN"), require = 1)
    private float hengst$rain(float vanilla) {
        if (!HengstModernMod.ENABLED || !((Object) this instanceof ClientLevel)) {
            return vanilla;
        }
        return ModernWorld.rain(HengstModernMod.core(), vanilla);
    }

    @ModifyReturnValue(method = "getThunderLevel", at = @At("RETURN"), require = 1)
    private float hengst$thunder(float vanilla) {
        if (!HengstModernMod.ENABLED || !((Object) this instanceof ClientLevel)) {
            return vanilla;
        }
        return ModernWorld.thunder(HengstModernMod.core(), vanilla);
    }
}
