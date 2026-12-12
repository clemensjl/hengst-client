package io.github.clemensjl.hengst.mod.common.platform;

/**
 * Read-only view of the player's equipment and active effects. Call only from the client tick (client thread).
 *
 * <p>Stacks and effects are opaque handles: the game's own objects, compared by reference only and never kept beyond
 * the next tick (like {@link GameView#worldIdentity()}). A module may hand a handle it read in the tick to
 * {@link Canvas#item} or {@link Canvas#effectIcon} until the next tick. Every method except {@link #effectName} must
 * not allocate; the methods taking a handle accept only handles this view returned since the last tick.
 */
public interface ItemView {
    /** Nothing equipped, no effects. Allocates nothing. */
    ItemView NONE = new ItemView() {
        @Override
        public Object armor(int slot) {
            return null;
        }

        @Override
        public Object mainHand() {
            return null;
        }

        @Override
        public Object offHand() {
            return null;
        }

        @Override
        public int damage(Object stack) {
            return 0;
        }

        @Override
        public int maxDamage(Object stack) {
            return 0;
        }

        @Override
        public int count(Object stack) {
            return 0;
        }

        @Override
        public int effectCount() {
            return 0;
        }

        @Override
        public Object effect(int index) {
            return null;
        }

        @Override
        public int effectTicksLeft(Object effect) {
            return 0;
        }

        @Override
        public int effectAmplifier(Object effect) {
            return 0;
        }

        @Override
        public String effectName(Object effect) {
            return "";
        }
    };

    /** Armour slots for {@link #armor}. */
    int HEAD = 0;
    int CHEST = 1;
    int LEGS = 2;
    int FEET = 3;

    /** The stack in this armour slot, or null when it is empty (or outside a world). */
    Object armor(int slot);

    /** The stack in the main hand, or null. */
    Object mainHand();

    /** The stack in the off hand, or null; always null on 1.8.9. */
    Object offHand();

    /** Damage taken, 0 to {@link #maxDamage}; 0 when the item cannot be damaged. */
    int damage(Object stack);

    /** Durability of the undamaged item; 0 when the item cannot be damaged. */
    int maxDamage(Object stack);

    /** Number of items in the stack. */
    int count(Object stack);

    /** Number of active effects; 0 outside a world. */
    int effectCount();

    /** The effect at {@code index} (0 to {@link #effectCount()} - 1), in the game's order. */
    Object effect(int index);

    /** Ticks left; -1 for an effect without end. */
    int effectTicksLeft(Object effect);

    /** 0 for level I. */
    int effectAmplifier(Object effect);

    /** The effect's name translated by the game, without level. May allocate: call only when the effects changed. */
    String effectName(Object effect);

    /** Kinds for {@link #inventoryCount}. */
    int ARROWS = 0;
    int POTIONS = 1;
    int TOTEMS = 2;

    /**
     * Items of one kind in the whole inventory (main inventory, hotbar, off hand): {@link #ARROWS} every arrow (on the
     * modern versions also spectral and tipped arrows), {@link #POTIONS} every potion item (drinkable, splash,
     * lingering), {@link #TOTEMS} totems of undying (0 on 1.8.9, which has none). 0 outside a world. Called from the
     * tick, at most every few ticks; must not allocate. The default is 0.
     */
    default int inventoryCount(int kind) {
        return 0;
    }

    /**
     * Takes a snapshot of the items in the hotbar and the off hand that are on cooldown now, one entry per cooldown
     * group (two stacks of ender pearls are one entry), in slot order (hotbar 1 to 9, then the off hand), and returns
     * its size. Only the modern versions have item cooldowns; 1.8.9 and the default return 0. Call once per tick
     * before {@link #cooldownStack} and {@link #cooldownTicksLeft}; must not allocate.
     */
    default int cooldownCount() {
        return 0;
    }

    /** The stack of snapshot entry {@code index}: an opaque handle for {@link Canvas#item}, valid until the next tick. */
    default Object cooldownStack(int index) {
        return null;
    }

    /** Ticks left on the cooldown of snapshot entry {@code index}, at least 1. */
    default int cooldownTicksLeft(int index) {
        return 0;
    }
}
