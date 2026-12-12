package io.github.clemensjl.hengst.mod.legacy.mixin;

import java.util.List;
import net.minecraft.client.gl.PostProcessShader;
import net.minecraft.client.gl.ShaderEffect;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

/** 48: the private pass list of a {@code ShaderEffect}, to set the blur radius of the menu blur's passes. */
@Mixin(ShaderEffect.class)
public interface ShaderEffectAccessor {
    @Accessor("passes")
    List<PostProcessShader> hengst$passes();
}
