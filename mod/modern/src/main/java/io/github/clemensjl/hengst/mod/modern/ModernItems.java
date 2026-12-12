package io.github.clemensjl.hengst.mod.modern;

import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import io.github.clemensjl.hengst.mod.modern.mixin.CooldownInstanceAccessor;
import io.github.clemensjl.hengst.mod.modern.mixin.ItemCooldownsAccessor;
import java.util.Arrays;
import java.util.Collection;
import java.util.Map;
import java.util.function.Consumer;
import java.util.function.Supplier;
import net.minecraft.resources.Identifier;
import net.minecraft.tags.ItemTags;
import net.minecraft.world.effect.MobEffectInstance;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.LivingEntity;
import net.minecraft.world.entity.player.Inventory;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemCooldowns;
import net.minecraft.world.item.ItemStack;
import net.minecraft.world.item.Items;
import net.minecraft.world.item.PotionItem;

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
    private final CooldownList cooldowns = new CooldownList();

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
     * 14: items of a kind in the main inventory (hotbar included, slots 0 to 35) and the off hand; armour slots hold no
     * arrows, potions or totems. {@code ItemStack.is(tag)} is a holder lookup, {@code getItem} a list read: allocation
     * free.
     */
    @Override
    public int inventoryCount(int kind) {
        LivingEntity e = player.get();
        if (!(e instanceof Player)) {
            return 0;
        }
        Inventory inv = ((Player) e).getInventory();
        int n = 0;
        for (int slot = 0; slot < Inventory.INVENTORY_SIZE; slot++) {
            n += countOf(kind, inv.getItem(slot));
        }
        return n + countOf(kind, inv.getItem(Inventory.SLOT_OFFHAND));
    }

    private static int countOf(int kind, ItemStack s) {
        if (s.isEmpty()) {
            return 0;
        }
        boolean match;
        switch (kind) {
            case ARROWS:
                match = s.is(ItemTags.ARROWS);
                break;
            case POTIONS:
                match = s.getItem() instanceof PotionItem; // drinkable, splash and lingering
                break;
            case TOTEMS:
                match = s.is(Items.TOTEM_OF_UNDYING);
                break;
            default:
                match = false;
        }
        return match ? s.getCount() : 0;
    }

    /**
     * 22: this tick's items on cooldown in the hotbar (slots 0 to 8) and the off hand, one per cooldown group. The ticks
     * left are the group's {@code endTime} minus the cooldowns' {@code tickCount} (accessor mixins); the group lookup
     * reads a component or the item's registry key. Allocation free.
     */
    @Override
    public int cooldownCount() {
        cooldowns.clear();
        LivingEntity e = player.get();
        if (!(e instanceof Player)) {
            return 0;
        }
        Player p = (Player) e;
        ItemCooldowns itemCooldowns = p.getCooldowns();
        ItemCooldownsAccessor access = (ItemCooldownsAccessor) itemCooldowns;
        Map<?, ?> map = access.hengst$cooldowns();
        if (map.isEmpty()) {
            return 0;
        }
        int now = access.hengst$tickCount();
        Inventory inv = p.getInventory();
        for (int slot = 0; slot <= Inventory.SLOT_OFFHAND; slot = slot == 8 ? Inventory.SLOT_OFFHAND : slot + 1) {
            ItemStack s = inv.getItem(slot);
            if (s.isEmpty()) {
                continue;
            }
            Identifier group = itemCooldowns.getCooldownGroup(s);
            Object entry = map.get(group);
            if (entry != null) {
                cooldowns.add(s, group, ((CooldownInstanceAccessor) entry).hengst$endTime() - now);
            }
        }
        return cooldowns.size();
    }

    @Override
    public Object cooldownStack(int index) {
        return cooldowns.stack(index);
    }

    @Override
    public int cooldownTicksLeft(int index) {
        return cooldowns.ticks(index);
    }

    /**
     * The cooldowns of one tick: at most {@link #MAX} entries, one per group (compared with {@code equals}), entries
     * with no ticks left skipped. Reused arrays; slots behind the count are cleared so no stack is kept.
     */
    static final class CooldownList {
        static final int MAX = 10;
        private final Object[] stacks = new Object[MAX];
        private final Object[] groups = new Object[MAX];
        private final int[] ticks = new int[MAX];
        private int size;

        void clear() {
            for (int i = 0; i < size; i++) {
                stacks[i] = null;
                groups[i] = null;
            }
            size = 0;
        }

        void add(Object stack, Object group, int ticksLeft) {
            if (ticksLeft <= 0 || size == MAX) {
                return;
            }
            for (int i = 0; i < size; i++) {
                if (groups[i].equals(group)) {
                    return;
                }
            }
            stacks[size] = stack;
            groups[size] = group;
            ticks[size] = ticksLeft;
            size++;
        }

        int size() {
            return size;
        }

        Object stack(int i) {
            return i >= 0 && i < size ? stacks[i] : null;
        }

        int ticks(int i) {
            return i >= 0 && i < size ? ticks[i] : 0;
        }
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
