package io.github.clemensjl.hengst.mod.modern.mixin;

import java.util.Map;
import net.minecraft.world.item.ItemCooldowns;
import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

/**
 * 22: the remaining ticks of a cooldown. {@code ItemCooldowns} only exposes the share left ({@code getCooldownPercent});
 * the ticks are {@code endTime - tickCount} of the group's entry in its private map (1.21.11 and 26.3 alike).
 */
@Mixin(ItemCooldowns.class)
public interface ItemCooldownsAccessor {
    @Accessor("cooldowns")
    Map<?, ?> hengst$cooldowns();

    @Accessor("tickCount")
    int hengst$tickCount();
}
