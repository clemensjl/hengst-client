package io.github.clemensjl.hengst.mod.legacy;

import io.github.clemensjl.hengst.mod.common.platform.MapView;
import java.util.function.IntUnaryOperator;
import net.minecraft.block.BlockState;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.world.ClientWorld;
import net.minecraft.entity.player.ClientPlayerEntity;
import net.minecraft.util.math.BlockPos;
import net.minecraft.world.chunk.Chunk;

/**
 * 44 and 45 on 1.8.9: the loaded surface for the minimap, dimension ids, and the camera of the HUD frame.
 *
 * <p>Surface: only chunks the client holds ({@code ClientChunkProvider.getChunk} hands out an empty chunk for every
 * other one, so {@code Chunk.isEmpty()} is the loaded check; {@code chunkExists} is always true on the client), the top
 * from the chunk's height map, the colour from {@code Block.getMaterialColor} as the game's maps use it. No entities,
 * below the top only in the Nether, at the player's level ({@link #column}). One instance; nothing is allocated per column.
 */
final class LegacyMap implements MapView {
    /** Blocks without a map colour skipped below the top before a column stays dark. */
    static final int SKIP = 4;
    static final float DEFAULT_FOV = 70f;

    /** The tick delta of the HUD frame being drawn (HengstLegacyMod.onHud); render thread. */
    private static float frameDelta = 1f;

    private final BlockPos.Mutable pos = new BlockPos.Mutable();
    private final IntUnaryOperator colourAt = this::colourAt;
    private ClientWorld world;
    private int columnX;
    private int columnZ;

    @Override
    public long surface(int x, int z) {
        ClientWorld w = MinecraftClient.getInstance().world;
        if (w == null) {
            return UNLOADED;
        }
        Chunk chunk = w.getChunk(x >> 4, z >> 4);
        if (chunk == null || chunk.isEmpty()) {
            return UNLOADED;
        }
        world = w;
        columnX = x;
        columnZ = z;
        try {
            ClientPlayerEntity p = MinecraftClient.getInstance().player;
            boolean sliced = p != null && w.dimension != null && ceiling(w.dimension.getType());
            int playerY = sliced ? (int) Math.floor(p.y) : 0;
            return column(sliced, chunk.getHighestBlockY(x & 15, z & 15), playerY, colourAt);
        } finally {
            world = null;
        }
    }

    private int colourAt(int y) {
        pos.setPosition(columnX, y, columnZ);
        BlockState state = world.getBlockState(pos);
        return state.getBlock().getMaterialColor(state).color;
    }

    /** The first block with a map colour from {@code top - 1} down, at most {@link #SKIP} deeper, never below 0. */
    static long surface(int top, IntUnaryOperator colourAt) {
        for (int y = top - 1; y >= 0 && y >= top - 1 - SKIP; y--) {
            int c = colourAt.applyAsInt(y);
            if (c != 0) {
                return MapView.pack(y, c);
            }
        }
        return UNLOADED;
    }

    /** The ids of the newer versions for the three vanilla dimensions, so a list reads the same; others by number. */
    static String dimensionId(int type) {
        switch (type) {
            case 0:
                return "minecraft:overworld";
            case -1:
                return "minecraft:the_nether";
            case 1:
                return "minecraft:the_end";
            default:
                return "legacy:dim_" + type;
        }
    }

    static double lerp(double previous, double current, float delta) {
        return previous + (current - previous) * delta;
    }

    /**
     * The game's three views (0 first person, 1 third person from behind, freelook too, 2 from the front) all have a
     * camera the markers can follow; any other value has none.
     */
    static boolean detached(int perspective) {
        return perspective < 0 || perspective > 2;
    }

    /** The front view (2) looks back at the player: the view's yaw turned by 180 degrees. */
    static float viewYaw(float yaw, int perspective) {
        return perspective == 2 ? yaw + 180f : yaw;
    }

    /** The front view (2) looks back at the player: the view's pitch mirrored. */
    static float viewPitch(float pitch, int perspective) {
        return perspective == 2 ? -pitch : pitch;
    }

    /**
     * One coordinate of the camera: in first person the eyes ({@code feet + eye}); in third person the feet plus the
     * offset {@code net.minecraft.client.render.Camera.update} unprojected from the frame's own model-view matrix
     * (relative to the camera entity's interpolated feet; the game's distance, wall clipping and freelook included).
     */
    static double cameraCoord(double feet, double eye, double offset, int perspective) {
        return perspective == 0 ? feet + eye : feet + offset;
    }

    /** Blocks below the player's head the Nether map looks for a floor before a column stays dark. */
    static final int SLICE_DEPTH = 32;

    /** Only the Nether (type -1) has a ceiling; the overworld and the End are mapped from the top, as before. */
    static boolean ceiling(int dimensionType) {
        return dimensionType == -1;
    }

    /**
     * The minimap column. Without a ceiling the top surface ({@link #surface(int, IntUnaryOperator)}), wherever the
     * player is, so the overworld never shows caves. Under a ceiling the level of the player: from the head block
     * ({@code playerY + 1}, never above the top block) down at most {@link #SLICE_DEPTH} blocks, never below 0, the
     * first block with a map colour (a wall at head height, else the floor); {@link MapView#UNLOADED} if none.
     */
    static long column(boolean ceiling, int top, int playerY, IntUnaryOperator colourAt) {
        if (!ceiling) {
            return surface(top, colourAt);
        }
        int start = Math.min(playerY + 1, top - 1);
        for (int y = start; y >= 0 && y >= start - SLICE_DEPTH; y--) {
            int c = colourAt.applyAsInt(y);
            if (c != 0) {
                return MapView.pack(y, c);
            }
        }
        return UNLOADED;
    }

    static float fov(float lastWorldFov) {
        return lastWorldFov >= 1f && lastWorldFov <= 179f ? lastWorldFov : DEFAULT_FOV;
    }

    static void frameDelta(float delta) {
        frameDelta = delta;
    }

    static float frameDelta() {
        return frameDelta;
    }
}
