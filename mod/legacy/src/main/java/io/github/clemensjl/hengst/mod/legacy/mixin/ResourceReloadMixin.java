package io.github.clemensjl.hengst.mod.legacy.mixin;

import io.github.clemensjl.hengst.mod.legacy.HengstLegacyMod;
import io.github.clemensjl.hengst.mod.legacy.LegacyPlatform;
import net.minecraft.client.MinecraftClient;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * The end of every resource reload: {@code MinecraftClient.reloadResources()V} rebuilds the pack list from the selected
 * packs (and a server pack) and reloads the resource manager; the pack screen, F3+T and a downloaded or removed server
 * pack call it (the concurrent variant schedules it on the client thread). Its one return is reached after a failed
 * reload too, when the game has cleared the selection. No Legacy Fabric API event covers this reload.
 */
@Mixin(MinecraftClient.class)
abstract class ResourceReloadMixin {
    @Inject(method = "reloadResources()V", at = @At("TAIL"), require = 1)
    private void hengst$onReloaded(CallbackInfo ci) {
        if (!HengstLegacyMod.ENABLED) {
            return;
        }
        LegacyPlatform.onResourcesReloaded();
    }
}
