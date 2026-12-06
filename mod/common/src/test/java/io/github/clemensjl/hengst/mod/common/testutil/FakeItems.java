package io.github.clemensjl.hengst.mod.common.testutil;

import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import java.util.ArrayList;
import java.util.List;

/** Equipment and effects set by the test. Reading allocates nothing; handles are the objects below. */
public final class FakeItems implements ItemView {
    /** An item stack: damage 0 to maxDamage, maxDamage 0 for an item that cannot be damaged. */
    public static final class Stack {
        public final String name;
        public int damage;
        public int maxDamage;
        public int count = 1;

        public Stack(String name, int maxDamage) {
            this.name = name;
            this.maxDamage = maxDamage;
        }

        @Override
        public String toString() {
            return name;
        }
    }

    /** An active effect: ticks left (-1 without end), amplifier (0 for level I) and the translated name. */
    public static final class Effect {
        public String name;
        public int ticks;
        public int amplifier;

        public Effect(String name, int ticks, int amplifier) {
            this.name = name;
            this.ticks = ticks;
            this.amplifier = amplifier;
        }

        @Override
        public String toString() {
            return name;
        }
    }

    public final Object[] armor = new Object[4];
    public Object mainHand;
    public Object offHand;
    public final List<Effect> effects = new ArrayList<Effect>();
    /** How often {@link #effectName} was asked. */
    public int nameCalls;

    @Override
    public Object armor(int slot) {
        return armor[slot];
    }

    @Override
    public Object mainHand() {
        return mainHand;
    }

    @Override
    public Object offHand() {
        return offHand;
    }

    @Override
    public int damage(Object stack) {
        return ((Stack) stack).damage;
    }

    @Override
    public int maxDamage(Object stack) {
        return ((Stack) stack).maxDamage;
    }

    @Override
    public int count(Object stack) {
        return ((Stack) stack).count;
    }

    @Override
    public int effectCount() {
        return effects.size();
    }

    @Override
    public Object effect(int index) {
        return effects.get(index);
    }

    @Override
    public int effectTicksLeft(Object effect) {
        return ((Effect) effect).ticks;
    }

    @Override
    public int effectAmplifier(Object effect) {
        return ((Effect) effect).amplifier;
    }

    @Override
    public String effectName(Object effect) {
        nameCalls++;
        return ((Effect) effect).name;
    }

    /** Per kind ({@link ItemView#ARROWS}, {@link ItemView#POTIONS}, {@link ItemView#TOTEMS}). */
    public final int[] inventory = new int[3];
    /** How often {@link #inventoryCount} was asked. */
    public int inventoryCalls;
    /** Items on cooldown, in snapshot order, and their ticks left. */
    public final List<Object> cooldownStacks = new ArrayList<Object>();
    public final List<Integer> cooldownTicks = new ArrayList<Integer>();

    @Override
    public int inventoryCount(int kind) {
        inventoryCalls++;
        return inventory[kind];
    }

    @Override
    public int cooldownCount() {
        return cooldownStacks.size();
    }

    @Override
    public Object cooldownStack(int index) {
        return cooldownStacks.get(index);
    }

    @Override
    public int cooldownTicksLeft(int index) {
        return cooldownTicks.get(index);
    }
}
