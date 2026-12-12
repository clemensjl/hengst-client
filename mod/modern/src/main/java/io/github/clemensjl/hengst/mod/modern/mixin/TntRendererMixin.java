package io.github.clemensjl.hengst.mod.modern.mixin;

import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernWorld;
import net.minecraft.client.renderer.entity.TntRenderer;
import net.minecraft.client.renderer.entity.state.TntRenderState;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.item.PrimedTnt;
import net.minecraft.world.phys.Vec3;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Unique;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;

/**
 * 37 TNT countdown: at the end of {@code TntRenderer.extractRenderState(PrimedTnt, TntRenderState, F)} (both versions,
 * javap) the countdown becomes the state's name tag, which {@code EntityRenderer.submit} draws like any name, within
 * the game's own 64 blocks, not through blocks. The fuse is {@code PrimedTnt.getFuse()}, synced by the server. A custom name stays. The
 * tag sits at the top of the block: one shared position, since a cube's attachment does not turn with the entity.
 */
@Mixin(TntRenderer.class)
abstract class TntRendererMixin {
    @Unique
    private static final Vec3 TAG = new Vec3(0.0, 0.98, 0.0);

    @Inject(method = "extractRenderState(Lnet/minecraft/world/entity/item/PrimedTnt;Lnet/minecraft/client/renderer/entity/state/TntRenderState;F)V",
            at = @At("TAIL"), require = 1)
    private void hengst$countdown(PrimedTnt tnt, TntRenderState state, float partialTicks, CallbackInfo ci) {
        if (!HengstModernMod.ENABLED || state.nameTag != null || state.distanceToCameraSq >= 4096.0) {
            return;
        }
        Component label = ModernWorld.tntLabel(HengstModernMod.core(), tnt.getFuse());
        if (label != null) {
            state.nameTag = label;
            state.nameTagAttachment = TAG;
            // Drawn like a sneaking player's name: hidden behind blocks, so the countdown never shows TNT through a
            // wall (spec 1.4: no information beyond the game's own).
            state.isDiscrete = true;
        }
    }
}
