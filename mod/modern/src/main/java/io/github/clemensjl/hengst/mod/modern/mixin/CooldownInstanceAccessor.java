package io.github.clemensjl.hengst.mod.modern.mixin;

import org.spongepowered.asm.mixin.Mixin;
import org.spongepowered.asm.mixin.gen.Accessor;

/** 22: the end tick of one cooldown entry ({@code ItemCooldowns.CooldownInstance}, a record not visible outside). */
@Mixin(targets = "net.minecraft.world.item.ItemCooldowns$CooldownInstance")
public interface CooldownInstanceAccessor {
    @Accessor("endTime")
    int hengst$endTime();
}
