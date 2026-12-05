package io.github.clemensjl.hengst.mod.modern;

import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import java.util.Arrays;
import java.util.Collection;
import java.util.function.Consumer;
import java.util.function.Supplier;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.item.ItemStack;

/**
 * The core's view of the player's equipment and effects. The handles are the game's own {@link ItemStack} and
 * {@link MobEffectInstance} objects. Every read is a field or map lookup (verified on 1.21.11 and 26.3:
 * {@code getItemBySlot} reads an EnumMap, damage and maximum read the stack's components); only {@link #effectName}
 * allocates.
 */
final class ModernItems implements ItemView {
    private static final EquipmentSlot[] ARMOR = {
        EquipmentSlot.HEAD, EquipmentSlot.CHEST, EquipmentSlot.LEGS, EquipmentSlot.FEET
    };

    private final Supplier<? extends LivingEntity> player;
    private final Snapshot effects = new Snapshot();

    /** {@code player}: the local player while a world exists, otherwise null. Called once per read. */
    ModernItems(Supplier<? extends LivingEntity> player) {
        this.player = player;
    }

    @Override
    public Object armor(int slot) {
        LivingEntity p = player.get();
        if (p == null || slot < 0 || slot >= ARMOR.length) {
            return null;
        }
        return orNull(p.getItemBySlot(ARMOR[slot]));
    }

    @Override
    public Object mainHand() {
        LivingEntity p = player.get();
        return p == null ? null : orNull(p.getMainHandItem());
    }

    @Override
    public Object offHand() {
        LivingEntity p = player.get();
        return p == null ? null : orNull(p.getOffhandItem());
    }

    /** The game uses one shared empty stack (and empty stacks of air) where nothing is: null for the core. */
    private static ItemStack orNull(ItemStack stack) {
        return stack == null || stack.isEmpty() ? null : stack;
    }

    @Override
    public int damage(Object stack) {
        ItemStack s = (ItemStack) stack;
        return s.isDamageableItem() ? s.getDamageValue() : 0;
    }

    @Override
    public int maxDamage(Object stack) {
        ItemStack s = (ItemStack) stack;
        return s.isDamageableItem() ? s.getMaxDamage() : 0;
    }

    @Override
    public int count(Object stack) {
        return ((ItemStack) stack).getCount();
    }

    /**
     * Takes this tick's snapshot of the active effects (the core calls this first in its tick, then
     * {@link #effect}): {@code getActiveEffects()} is the live {@code values()} view of the player's effect map.
     */
    @Override
    public int effectCount() {
        LivingEntity p = player.get();
        return effects.take(p == null ? null : p.getActiveEffects());
    }

    @Override
    public Object effect(int index) {
        return effects.get(index);
    }

    @Override
    public int effectTicksLeft(Object effect) {
        MobEffectInstance e = (MobEffectInstance) effect;
        return e.isInfiniteDuration() ? -1 : e.getDuration();
    }

    @Override
    public int effectAmplifier(Object effect) {
        return ((MobEffectInstance) effect).getAmplifier();
    }

    /** As the inventory names it: the effect's translated description. Allocates. */
    @Override
    public String effectName(Object effect) {
        return ((MobEffectInstance) effect).getEffect().value().getDisplayName().getString();
    }

    /**
     * The effects of one tick in a reused array. Filled through {@code Collection.forEach} with this object as the
     * consumer: the game's collection is a {@code HashMap.values()} view, whose {@code forEach} walks the table without
     * an iterator, so a snapshot allocates nothing unless the array has to grow. Slots behind the current count are
     * cleared: no handle is kept beyond the tick after it left.
     */
    static final class Snapshot implements Consumer<Object> {
        private Object[] items = new Object[8];
        private int size;

        int take(Collection<?> source) {
            int before = size;
            size = 0;
            if (source != null) {
                source.forEach(this);
            }
            for (int i = size; i < before; i++) {
                items[i] = null;
            }
            return size;
        }

        Object get(int index) {
            return index >= 0 && index < size ? items[index] : null;
        }

        /** The backing array, for the tests. */
        Object[] array() {
            return items;
        }

        @Override
        public void accept(Object effect) {
            if (size == items.length) {
                items = Arrays.copyOf(items, size * 2);
            }
            items[size++] = effect;
        }
    }
}
