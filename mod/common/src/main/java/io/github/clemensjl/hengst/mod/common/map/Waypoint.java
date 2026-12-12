package io.github.clemensjl.hengst.mod.common.map;

/** One point the player set (feature 44): a cleaned name, block coordinates, the dimension and whether it is drawn. */
public final class Waypoint {
    private final String name;
    private final int x;
    private final int y;
    private final int z;
    private final String dimension;
    private final boolean visible;

    public Waypoint(String name, int x, int y, int z, String dimension, boolean visible) {
        this.name = name;
        this.x = x;
        this.y = y;
        this.z = z;
        this.dimension = dimension;
        this.visible = visible;
    }

    public String name() {
        return name;
    }

    public int x() {
        return x;
    }

    public int y() {
        return y;
    }

    public int z() {
        return z;
    }

    public String dimension() {
        return dimension;
    }

    public boolean visible() {
        return visible;
    }

    Waypoint withName(String n) {
        return new Waypoint(n, x, y, z, dimension, visible);
    }

    Waypoint withVisible(boolean v) {
        return new Waypoint(name, x, y, z, dimension, v);
    }
}
