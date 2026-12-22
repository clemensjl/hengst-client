package io.github.clemensjl.hengst.mod.modern.mixin;

import net.minecraft.client.KeyMapping;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

/**
 * 41: writes a key's down state directly. {@code KeyMapping.setDown} is overridden by {@code ToggleKeyMapping} (sprint
 * and sneak), which flips the state on a press while the game's own toggle option is on; the field itself is what
 * {@code isDown()} returns on 1.21.11 and 26.3 (verified in the mapped sources), so the forced state is exactly a held
 * key.
 */
@Mixin(KeyMapping.class)
public interface KeyMappingAccessor {
    @Accessor("isDown")
    void hengst$setDown(boolean down);
}
