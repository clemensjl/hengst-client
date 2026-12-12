package io.github.clemensjl.hengst.mod.modern.mixin;

//? if <26.1 {
/*import io.github.clemensjl.hengst.mod.modern.HengstModernMod;
import io.github.clemensjl.hengst.mod.modern.ModernRender;
import net.minecraft.client.renderer.RenderPipelines;
import net.minecraft.client.renderer.rendertype.RenderType;
import org.joml.Vector4fc;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.injection.At;
import org.spongepowered.asm.mixin.injection.ModifyArg;

// 40 glint colour, 1.21.11 only (listed in hengst.mixins.json on that node alone): RenderType.draw writes the draw's
// colour modulator (new Vector4f(1, 1, 1, 1)) with DynamicUniforms.writeTransform, which copies it; the glint shader
// multiplies its purple texture by it. For the glint pipeline the modulator becomes the chosen colour. Item, armour
// and trim glint all use RenderPipelines.GLINT.
@Mixin(RenderType.class)
abstract class GlintMixin {
    @ModifyArg(method = "draw", at = @At(value = "INVOKE",
            target = "Lnet/minecraft/client/renderer/DynamicUniforms;writeTransform(Lorg/joml/Matrix4fc;Lorg/joml/Vector4fc;Lorg/joml/Vector3fc;Lorg/joml/Matrix4fc;)Lcom/mojang/blaze3d/buffers/GpuBufferSlice;"),
            index = 1, require = 1)
    private Vector4fc hengst$glintColour(Vector4fc vanilla) {
        if (!HengstModernMod.ENABLED || ((RenderType) (Object) this).pipeline() != RenderPipelines.GLINT) {
            return vanilla;
        }
        return ModernRender.glintModulator(HengstModernMod.core(), vanilla);
    }
}
*///?}
