package io.github.clemensjl.hengst.mod.modern;

import io.github.clemensjl.hengst.mod.common.platform.MapView;
import java.util.function.IntUnaryOperator;
import net.minecraft.client.Minecraft;
import net.minecraft.client.multiplayer.ClientLevel;
import net.minecraft.client.player.LocalPlayer;
import net.minecraft.core.BlockPos;
import net.minecraft.world.level.levelgen.Heightmap;

/**
 * 45: the loaded surface for the minimap. Only columns of chunks the client holds ({@code ClientLevel.hasChunk}, which
 * never loads), the top from the client's {@code WORLD_SURFACE} height map, the colour from {@code MapColor} as the
 * game's own maps use it. No entities; below the top only under a ceiling, at the player's level ({@link #column}). One instance; nothing is allocated per column.
 */
final class ModernMap implements MapView {
    /** Blocks without a map colour (glass, air above a slab) skipped below the top before a column stays dark. */
    static final int SKIP = 4;
    static final float DEFAULT_FOV = 70f;

    private final BlockPos.MutableBlockPos pos = new BlockPos.MutableBlockPos();
    private final IntUnaryOperator colourAt = this::colourAt;
    private ClientLevel level;
    private int columnX;
    private int columnZ;

    @Override
    public long surface(int x, int z) {
        ClientLevel l = Minecraft.getInstance().level;
        if (l == null || !l.hasChunk(x >> 4, z >> 4)) {
            return UNLOADED;
        }
        level = l;
        columnX = x;
        columnZ = z;
        try {
            LocalPlayer p = Minecraft.getInstance().player;
            boolean sliced = p != null && l.dimensionType().hasCeiling();
            return column(sliced, l.getHeight(Heightmap.Types.WORLD_SURFACE, x, z), l.getMinY(),
                    sliced ? p.getBlockY() : 0, colourAt);
        } finally {
            level = null;
        }
    }

    private int colourAt(int y) {
        pos.set(columnX, y, columnZ);
        return level.getBlockState(pos).getMapColor(level, pos).col;
    }

    /**
     * The first block with a map colour from {@code top - 1} (the height map is one above the highest block) down, at
     * most {@link #SKIP} blocks deeper, never below {@code minY}; {@link MapView#UNLOADED} if there is none.
     */
    static long surface(int top, int minY, IntUnaryOperator colourAt) {
        for (int y = top - 1; y >= minY && y >= top - 1 - SKIP; y--) {
            int c = colourAt.applyAsInt(y);
            if (c != 0) {
                return MapView.pack(y, c);
            }
        }
        return UNLOADED;
    }

    /** Blocks below the player's head the map looks for a floor under a ceiling before a column stays dark. */
    static final int SLICE_DEPTH = 32;

    /**
     * The minimap column. Without a ceiling ({@code DimensionType.hasCeiling}, a property of the dimension, not of
     * where the player is) the top surface, so the overworld never shows caves. Under a ceiling (the Nether) the level
     * of the player: from the head block ({@code playerY + 1}, never above the top block) down at most
     * {@link #SLICE_DEPTH} blocks, never below {@code minY}, the first block with a map colour (a wall at head height,
     * else the floor); {@link MapView#UNLOADED} if none.
     */
    static long column(boolean ceiling, int top, int minY, int playerY, IntUnaryOperator colourAt) {
        if (!ceiling) {
            return surface(top, minY, colourAt);
        }
        int start = Math.min(playerY + 1, top - 1);
        for (int y = start; y >= minY && y >= start - SLICE_DEPTH; y--) {
            int c = colourAt.applyAsInt(y);
            if (c != 0) {
                return MapView.pack(y, c);
            }
        }
        return UNLOADED;
    }

    /** The FOV for the waypoint markers: the world FOV the zoom hook saw last, or the default before the first frame. */
    static float fov(float lastWorldFov) {
        return lastWorldFov >= 1f && lastWorldFov <= 179f ? lastWorldFov : DEFAULT_FOV;
    }
}
