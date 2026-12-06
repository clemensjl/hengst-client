package io.github.clemensjl.hengst.mod.modern.mixin;

import net.minecraft.client.renderer.texture.DynamicTexture;
import net.minecraft.client.renderer.texture.OverlayTexture;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

/**
 * 27: the 16 x 16 texture behind every entity's hurt tint and creeper flash. Its rows 0 to 7 hold the hurt colour (the
 * game fills them once with 0xB2FF0000 in the constructor, identical on 1.21.11 and 26.3); the adapter refills those
 * rows with the hit colour and uploads the texture again when the colour changes.
 */
@Mixin(OverlayTexture.class)
public interface OverlayTextureAccessor {
    @Accessor("texture")
    DynamicTexture hengst$texture();
}
