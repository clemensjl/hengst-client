package io.github.clemensjl.hengst.mod.legacy;

import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import java.util.Arrays;
import java.util.Collection;
import java.util.function.Consumer;
import java.util.function.Supplier;
import net.minecraft.client.resource.language.I18n;
import net.minecraft.entity.effect.StatusEffect;
import net.minecraft.entity.effect.StatusEffectInstance;
import net.minecraft.entity.player.PlayerEntity;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.item.Items;

/**
 * The core's view of the player's equipment and effects on 1.8.9. The handles are the game's own {@link ItemStack}
 * and {@link StatusEffectInstance} objects; an empty slot is null in this version. Every read is a field or array read
 * ({@code ItemStack.isDamageable} also looks up the "Unbreakable" tag, a map lookup); only {@link #effectName}
 * allocates. There is no off hand.
 */
final class LegacyItems implements ItemView {
    private final Supplier<? extends PlayerEntity> player;
    private final Snapshot effects = new Snapshot();

    /** {@code player}: the local player while a world exists, otherwise null. Called once per read. */
    LegacyItems(Supplier<? extends PlayerEntity> player) {
        this.player = player;
    }

    /** {@code PlayerInventory.armor} holds the boots at 0 and the helmet at 3; -1 for a slot that does not exist. */
    static int armorIndex(int slot) {
        return slot < HEAD || slot > FEET ? -1 : 3 - slot;
    }

    @Override
    public Object armor(int slot) {
        PlayerEntity p = player.get();
        int i = armorIndex(slot);
        return p == null || i < 0 ? null : p.inventory.armor[i];
    }

    @Override
    public Object mainHand() {
        PlayerEntity p = player.get();
        return p == null ? null : p.inventory.getMainHandStack();
    }

    @Override
    public Object offHand() {
        return null;
    }

    /**
     * 14: items of a kind in the main inventory ({@code PlayerInventory.main}, hotbar included; empty slots are null).
     * Arrows are the one arrow item, potions every potion item (drinkable and splash are one item here); totems do not
     * exist in this version. Array reads only.
     */
    @Override
    public int inventoryCount(int kind) {
        PlayerEntity p = player.get();
        if (p == null || (kind != ARROWS && kind != POTIONS)) {
            return 0;
        }
        return count(p.inventory.main, kind == ARROWS ? Items.ARROW : Items.POTION);
    }

    /** The summed stack sizes of one item in the slots; null slots skipped. */
    static int count(ItemStack[] slots, Item item) {
        int n = 0;
        for (ItemStack s : slots) {
            if (s != null && s.getItem() == item) {
                n += s.count;
            }
        }
        return n;
    }

    /** {@code getDamage} is also the metadata of items that cannot be damaged (wool colour): only for damageable ones. */
    @Override
    public int damage(Object stack) {
        ItemStack s = (ItemStack) stack;
        return s.isDamageable() ? s.getDamage() : 0;
    }

    @Override
    public int maxDamage(Object stack) {
        ItemStack s = (ItemStack) stack;
        return s.isDamageable() ? s.getMaxDamage() : 0;
    }

    @Override
    public int count(Object stack) {
        return ((ItemStack) stack).count;
    }

    /**
     * Takes this tick's snapshot of the active effects (the core calls this first in its tick, then {@link #effect}):
     * {@code getStatusEffectInstances()} is the live {@code values()} view of the player's effect map.
     */
    @Override
    public int effectCount() {
        PlayerEntity p = player.get();
        return effects.take(p == null ? null : p.getStatusEffectInstances());
    }

    @Override
    public Object effect(int index) {
        return effects.get(index);
    }

    /**
     * -1 for an effect the server sent as permanent (duration 32767 or more on the wire), which the game shows as
     * "**:**".
     */
    @Override
    public int effectTicksLeft(Object effect) {
        StatusEffectInstance e = (StatusEffectInstance) effect;
        return e.isPermanent() ? -1 : e.getDuration();
    }

    @Override
    public int effectAmplifier(Object effect) {
        return ((StatusEffectInstance) effect).getAmplifier();
    }

    /** As the inventory screen names it. Allocates. */
    @Override
    public String effectName(Object effect) {
        StatusEffect type = type((StatusEffectInstance) effect);
        return type == null ? "" : I18n.translate(type.getTranslationKey());
    }

    /** The effect type of an instance, or null for an id the game does not know. */
    static StatusEffect type(StatusEffectInstance effect) {
        int id = effect.getEffectId();
        return id >= 0 && id < StatusEffect.STATUS_EFFECTS.length ? StatusEffect.STATUS_EFFECTS[id] : null;
    }

    /**
     * The effects of one tick in a reused array, filled through {@code Collection.forEach} with this object as the
     * consumer: the game's collection is a {@code HashMap.values()} view, whose {@code forEach} (Java 8 and later)
     * walks the table without an iterator, so a snapshot allocates nothing unless the array has to grow. Slots behind
     * the current count are cleared: no handle is kept beyond the tick after it left.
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
