package io.github.clemensjl.hengst.mod.common.map;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.hud.HudModule;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.DynamicImage;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import io.github.clemensjl.hengst.mod.common.platform.MapView;
import java.util.Arrays;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * Minimap (feature 45): a north-up picture of {@link #SIZE} x {@link #SIZE} blocks around the player, coloured like
 * the game's own maps (map colour of the top block, three shades against the north neighbour).
 *
 * <ul>
 *   <li>Fair by construction: it reads only {@link MapView}, the top surface of chunks the client holds. No entities,
 *       no players. In a dimension without a ceiling the top surface, never a cave view; in a dimension with a ceiling
 *       (the Nether) the adapters map the level of the player instead of the roof.</li>
 *   <li>Cost: at most {@link #BUDGET} columns per client tick (a full picture every {@link #TICKS_PER_SCAN} ticks), at
 *       most one texture upload per tick, nothing in the frame but one image and a few rectangles; no allocation after
 *       the texture exists. Moving shifts the picture instead of reading it again. No thread.</li>
 *   <li>Lockable per server (spec 9): when the gate closes the texture is released and the picture forgotten in the
 *       same pass; nothing is read while locked.</li>
 * </ul>
 * Client thread.
 */
public final class MinimapModule extends HudModule {
    public static final int NUMBER = 45;
    public static final int SIZE = 128;
    public static final int BUDGET = 1024;
    public static final int TICKS_PER_SCAN = SIZE * SIZE / BUDGET;
    public static final int UNLOADED_COLOR = 0xFF101418;
    static final int PLAYER_COLOR = 0xFFFFFFFF;
    static final int WAYPOINT_COLOR = 0xFF55FFFF;
    private static final int HALF = SIZE / 2;
    private static final int NO_HEIGHT = Integer.MIN_VALUE;

    static final OptionSpec SIZE_OPTION = OptionSpec.intRange("size", 96, 64, 160);
    private static final List<OptionSpec> OPTIONS = Collections.singletonList(SIZE_OPTION);

    private final int[] pixels = new int[SIZE * SIZE];
    private final int[] heights = new int[SIZE * SIZE];
    private DynamicImage image;
    private boolean imageFailed;
    private boolean changed;
    private Object identity;
    private boolean centred;
    private int centreX;
    private int centreZ;
    private int scan;
    private WaypointsFeature waypoints;

    public MinimapModule() {
        super("minimap", NUMBER, FeatureGroup.HUD, EnumSet.allOf(GameVersion.class));
        clear();
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public String hintKey() {
        return "hengst.hint.minimap";
    }

    @Override
    public Anchor defaultAnchor() {
        return Anchor.TOP_RIGHT;
    }

    @Override
    public int defaultOffsetX() {
        return 0;
    }

    @Override
    public int defaultOffsetY() {
        return 0;
    }

    /** The waypoints drawn as dots (the core wires feature 44 in); null draws none. */
    public void setWaypoints(WaypointsFeature waypoints) {
        this.waypoints = waypoints;
    }

    @Override
    public void onGateChanged(boolean on) {
        if (!on) {
            release();
        }
    }

    private void release() {
        DynamicImage img = image;
        image = null;
        imageFailed = false;
        if (img != null) {
            img.close();
        }
        clear();
        identity = null;
        centred = false;
    }

    private void clear() {
        Arrays.fill(pixels, UNLOADED_COLOR);
        Arrays.fill(heights, NO_HEIGHT);
        scan = 0;
        changed = true;
    }

    @Override
    public int width(Canvas c, ModuleConfig cfg) {
        return cfg.integer(SIZE_OPTION);
    }

    @Override
    public int height(Canvas c, ModuleConfig cfg) {
        return width(c, cfg);
    }

    @Override
    public void tick(HudContext ctx, ModuleConfig cfg) {
        if (!FeatureState.on(NUMBER)) {
            return;
        }
        GameView game = ctx.platform().game();
        if (!game.inWorld()) {
            if (identity != null) {
                clear();
                identity = null;
                centred = false;
            }
            return;
        }
        Object id = game.worldIdentity();
        if (id != identity) {
            identity = id;
            clear();
            centred = false;
        }
        int x = (int) Math.floor(game.playerX());
        int z = (int) Math.floor(game.playerZ());
        if (!centred) {
            centreX = x;
            centreZ = z;
            centred = true;
        } else if (x != centreX || z != centreZ) {
            shift(x - centreX, z - centreZ);
            centreX = x;
            centreZ = z;
        }
        MapView map = ctx.platform().map();
        for (int n = 0; n < BUDGET; n++) {
            int i = scan;
            scan = i + 1 == pixels.length ? 0 : i + 1;
            int row = i / SIZE;
            int col = i - row * SIZE;
            long s = map.surface(centreX - HALF + col, centreZ - HALF + row);
            int colour;
            int y;
            if (s == MapView.UNLOADED) {
                colour = UNLOADED_COLOR;
                y = NO_HEIGHT;
            } else {
                y = MapView.y(s);
                int north = row == 0 ? NO_HEIGHT : heights[i - SIZE];
                colour = shade(MapView.rgb(s), north == NO_HEIGHT || north == y ? 220 : y > north ? 255 : 180);
            }
            heights[i] = y;
            if (pixels[i] != colour) {
                pixels[i] = colour;
                changed = true;
            }
        }
        upload(ctx);
    }

    private void upload(HudContext ctx) {
        if (image == null && !imageFailed) {
            image = ctx.platform().createImage(SIZE, SIZE);
            imageFailed = image == null;
            changed = true;
        }
        if (image != null && changed) {
            image.upload(pixels);
            changed = false;
        }
    }

    static int shade(int rgb, int factor) {
        int r = ((rgb >> 16) & 0xFF) * factor / 255;
        int g = ((rgb >> 8) & 0xFF) * factor / 255;
        int b = (rgb & 0xFF) * factor / 255;
        return 0xFF000000 | r << 16 | g << 8 | b;
    }

    /** Moves the picture by (dx, dz) blocks; the uncovered edge waits for the scan. */
    private void shift(int dx, int dz) {
        if (Math.abs(dx) >= SIZE || Math.abs(dz) >= SIZE) {
            clear();
            return;
        }
        int rowStart = dz >= 0 ? 0 : SIZE - 1;
        int rowStep = dz >= 0 ? 1 : -1;
        for (int r = rowStart; r >= 0 && r < SIZE; r += rowStep) {
            int from = r + dz;
            int base = r * SIZE;
            if (from < 0 || from >= SIZE) {
                Arrays.fill(pixels, base, base + SIZE, UNLOADED_COLOR);
                Arrays.fill(heights, base, base + SIZE, NO_HEIGHT);
                continue;
            }
            int src = from * SIZE;
            int lo = Math.max(0, -dx);
            int hi = Math.min(SIZE, SIZE - dx);
            System.arraycopy(pixels, src + lo + dx, pixels, base + lo, hi - lo);
            System.arraycopy(heights, src + lo + dx, heights, base + lo, hi - lo);
            if (dx > 0) {
                Arrays.fill(pixels, base + SIZE - dx, base + SIZE, UNLOADED_COLOR);
                Arrays.fill(heights, base + SIZE - dx, base + SIZE, NO_HEIGHT);
            } else if (dx < 0) {
                Arrays.fill(pixels, base, base - dx, UNLOADED_COLOR);
                Arrays.fill(heights, base, base - dx, NO_HEIGHT);
            }
        }
        changed = true;
    }

    @Override
    public void render(Canvas c, ModuleConfig cfg, HudContext ctx) {
        DynamicImage img = image;
        if (img == null || !centred || !FeatureState.on(NUMBER)) {
            return;
        }
        int size = width(c, cfg);
        c.image(img, 0, 0, size, size);
        int mid = size / 2;
        WaypointsFeature wp = waypoints;
        if (wp != null && wp.active()) {
            List<Waypoint> pts = wp.points();
            for (int i = 0; i < pts.size(); i++) {
                Waypoint p = pts.get(i);
                int dx = p.x() - centreX;
                int dz = p.z() - centreZ;
                if (!p.visible() || !wp.here(p) || dx < -HALF || dx >= HALF || dz < -HALF || dz >= HALF) {
                    continue;
                }
                int px = (dx + HALF) * size / SIZE;
                int pz = (dz + HALF) * size / SIZE;
                c.fill(px - 1, pz - 1, px + 1, pz + 1, WAYPOINT_COLOR);
            }
        }
        c.fill(mid - 1, mid - 1, mid + 1, mid + 1, PLAYER_COLOR);
    }
}
