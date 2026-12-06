package io.github.clemensjl.hengst.mod.legacy.mixin;

import net.minecraft.client.option.KeyBinding;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

/**
 * 41: the private {@code boolean pressed} behind {@code KeyBinding.isPressed()}. Written directly, not through the
 * static {@code setKeyPressed(IZ)V}: that one looks a binding up by key code and would also press every other binding
 * on the same key.
 */
@Mixin(KeyBinding.class)
public interface KeyBindingAccessor {
    @Accessor("pressed")
    void hengst$setPressed(boolean pressed);
}
