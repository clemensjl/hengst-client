package io.github.clemensjl.hengst.mod.modern.mixin;

import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernRender;
import net.minecraft.client.renderer.GameRenderer;
import org.spongepowered.asm.mixin.Final;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.Shadow;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.Inject;
import org.spongepowered.asm.mixin.injection.callback.CallbackInfo;
//? if >=26.1 {
import java.util.List;
import net.minecraft.resources.Identifier;
//?} else {
/*import com.mojang.blaze3d.resource.CrossFrameResourcePool;
import net.minecraft.client.Minecraft;
*///?}

/**
 * 28 motion blur: the level's post effect after the world, before the GUI.
 * <ul>
 * <li>26.3: {@code GameRenderer.update} refills {@code requestedPostEffects} every frame (end of frame effect, the
 * player's effects, the spectator effect); the id goes last. The game prepares, applies and, once no longer requested,
 * closes it (persistent targets included); a chain that fails to load is skipped until the next resource reload.</li>
 * <li>1.21.11: {@code GameRenderer.render} runs the single spectator effect right after
 * {@code LevelRenderer.doEntityOutline()}; the chain runs at the same place, after it.</li>
 * </ul>
 */
@Mixin(GameRenderer.class)
abstract class MotionBlurMixin {
    //? if >=26.1 {
    @Shadow @Final private List<Identifier> requestedPostEffects;

    @Inject(method = "update", at = @At("TAIL"), require = 1)
    private void hengst$motionBlur(CallbackInfo ci) {
        if (!HengstModernMod.ENABLED) {
            return;
        }
        Identifier id = ModernRender.motionBlurEffect(HengstModernMod.core());
        if (id != null) {
            requestedPostEffects.add(id);
        }
    }
    //?} else {
    /*@Shadow @Final private Minecraft minecraft;
    @Shadow @Final private CrossFrameResourcePool resourcePool;

    @Inject(method = "render(Lnet/minecraft/client/DeltaTracker;Z)V", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/renderer/LevelRenderer;doEntityOutline()V", shift = At.Shift.AFTER),
            require = 1)
    private void hengst$motionBlur(CallbackInfo ci) {
        if (!HengstModernMod.ENABLED) {
            return;
        }
        ModernRender.processMotionBlur(minecraft, resourcePool);
    }
    *///?}
}
