package io.github.clemensjl.hengst.mod.common.map;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.DefaultKey;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import io.github.clemensjl.hengst.mod.common.restrict.HostNames;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;
import java.util.function.Consumer;

/**
 * Waypoints (feature 44): points the player sets with a key, one list per server (normalized host) or single player
 * world (save folder), stored by {@link WaypointStore}. Markers with name and distance are drawn in the HUD pass where
 * the camera sees the point; nothing else of the world is shown.
 *
 * <ul>
 *   <li>Lockable per server (spec 9): when the gate closes, pending changes are written, the list leaves memory and
 *       nothing is drawn from the same frame on; the key does nothing. The file stays.</li>
 *   <li>Names are foreign text when read from a file and are always cleaned ({@link WaypointCodec#name}); they are
 *       drawn as plain text.</li>
 *   <li>The list key, rename and remove work through {@link WaypointListScreen}; nothing is sent anywhere and nothing
 *       goes to the clipboard.</li>
 *   <li>Where the version cannot say where the camera is ({@link GameView#cameraDetached}), no marker is drawn.</li>
 * </ul>
 * Client thread.
 */
public final class WaypointsFeature extends VanillaTweak {
    public static final int NUMBER = 44;
    /** Ticks between the last change and the write (2 s). */
    public static final int SAVE_DELAY_TICKS = 40;
    /** Ticks until a save the full file thread refused is tried again (1 s); the change stays pending. */
    static final int RETRY_TICKS = 20;
    static final int MARKER_COLOR = 0xFF55FFFF;
    static final int LABEL_COLOR = 0xFFFFFFFF;

    static final OptionSpec NAMES = OptionSpec.toggle("names", true);
    static final OptionSpec DISTANCE = OptionSpec.toggle("distance", true);
    private static final List<OptionSpec> OPTIONS = Collections.unmodifiableList(Arrays.asList(NAMES, DISTANCE));
    private static final List<KeySpec> KEYS = Collections.unmodifiableList(Arrays.asList(
            new KeySpec("waypoints.add", DefaultKey.NONE, KeySpec.Mode.PRESS),
            new KeySpec("waypoints.list", DefaultKey.NONE, KeySpec.Mode.PRESS)));

    private WaypointStore store;
    private Runnable listOpener;
    private Consumer<String> warn = s -> { };

    private final ArrayList<Waypoint> points = new ArrayList<Waypoint>();
    private final List<Waypoint> view = Collections.unmodifiableList(points);
    private boolean showNames = true;
    private boolean showDistance = true;

    private Object identity;
    private String key;
    private String dimension;
    private boolean loading;
    private boolean readOnly;
    private boolean dirty;
    private int saveIn;
    private double px;
    private double py;
    private double pz;

    // Labels of the points in this dimension, rebuilt in the tick when a shown value changed; read by the frame.
    private String[] labels = new String[0];
    private int[] labelIndex = new int[0];
    private int[] labelDistance = new int[0];
    private int labelCount;
    private boolean labelsStale = true;

    public WaypointsFeature() {
        super("waypoints", NUMBER, FeatureGroup.COMFORT, EnumSet.allOf(GameVersion.class));
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public List<KeySpec> keys() {
        return KEYS;
    }

    @Override
    public String hintKey() {
        return "hengst.hint.waypoints";
    }

    public void setStore(WaypointStore store) {
        this.store = store;
    }

    /** What the list key does (the core opens {@link WaypointListScreen}). */
    public void setListOpener(Runnable opener) {
        this.listOpener = opener;
    }

    public void setWarnings(Consumer<String> warn) {
        this.warn = warn == null ? s -> { } : warn;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        showNames = cfg.bool(NAMES);
        showDistance = cfg.bool(DISTANCE);
        labelsStale = true;
    }

    @Override
    public void onGateChanged(boolean on) {
        if (on) {
            identity = null;
            return;
        }
        flush();
        points.clear();
        key = null;
        identity = null;
        loading = false;
        readOnly = false;
        labelCount = 0;
        labelsStale = true;
    }

    /** The points of the current server or world, all dimensions; empty while locked, loading or outside a world. */
    public List<Waypoint> points() {
        return view;
    }

    /** Whether the point lies in the dimension the player is in. */
    public boolean here(Waypoint p) {
        return p.dimension().equals(dimension);
    }

    /** True while the list cannot be saved (its file exists but could not be read). */
    public boolean readOnly() {
        return readOnly;
    }

    @Override
    public void onKey(int index, boolean down, long nowNanos) {
        if (!down || !active()) {
            return;
        }
        if (index == 0) {
            add();
        } else if (index == 1 && listOpener != null) {
            listOpener.run();
        }
    }

    private void add() {
        if (key == null || loading || readOnly || points.size() >= WaypointCodec.MAX_POINTS) {
            return;
        }
        int x = clamp((long) Math.floor(px), WaypointCodec.MAX_XZ);
        int z = clamp((long) Math.floor(pz), WaypointCodec.MAX_XZ);
        int y = (int) Math.max(WaypointCodec.MIN_Y, Math.min(WaypointCodec.MAX_Y, Math.floor(py)));
        points.add(new Waypoint("Waypoint " + (points.size() + 1), x, y, z, dimension, true));
        changed();
    }

    private static int clamp(long v, int max) {
        return (int) Math.max(-max, Math.min(max, v));
    }

    public void rename(int i, String name) {
        if (i >= 0 && i < points.size() && !readOnly) {
            points.set(i, points.get(i).withName(WaypointCodec.name(name)));
            changed();
        }
    }

    public void setVisible(int i, boolean visible) {
        if (i >= 0 && i < points.size() && !readOnly) {
            points.set(i, points.get(i).withVisible(visible));
            changed();
        }
    }

    public void remove(int i) {
        if (i >= 0 && i < points.size() && !readOnly) {
            points.remove(i);
            changed();
        }
    }

    private void changed() {
        dirty = true;
        saveIn = SAVE_DELAY_TICKS;
        labelsStale = true;
    }

    /**
     * Writes pending changes now (gate closing, leaving a world, client stop): ahead of any decoding work waiting on
     * the file thread. If even that is refused, the change is reported as lost.
     */
    public void flush() {
        if (!save(true)) {
            warn.accept("Hengst: could not save waypoints: the file thread is full");
        }
    }

    /** False if the file thread refused the save; the change then stays pending and is tried again. */
    private boolean save(boolean first) {
        if (dirty && key != null && !readOnly && store != null) {
            String json = WaypointCodec.write(points);
            if (!(first ? store.saveFirst(key, json) : store.save(key, json))) {
                saveIn = RETRY_TICKS;
                return false;
            }
        }
        dirty = false;
        saveIn = 0;
        return true;
    }

    @Override
    public void tick(GameView game) {
        if (store != null) {
            for (String w = store.pollWarning(); w != null; w = store.pollWarning()) {
                warn.accept("Hengst: " + w);
            }
        }
        if (!game.inWorld()) {
            if (identity != null) {
                leaveWorld();
            }
            return;
        }
        Object id = game.worldIdentity();
        if (id != identity) {
            identity = id;
            dimension = WaypointCodec.dimension(game.dimensionId());
            String k = keyOf(game);
            if (k == null ? key != null : !k.equals(key)) {
                flush();
                points.clear();
                key = k;
                readOnly = false;
                loading = k != null && store != null;
                if (loading && !store.load(k)) {
                    loading = false;
                    readOnly = true; // the file thread is full: never overwrite a list we did not read
                }
            }
            labelsStale = true;
        }
        if (store != null) {
            for (WaypointStore.Loaded r = store.poll(); r != null; r = store.poll()) {
                if (r.warning() != null) {
                    warn.accept("Hengst: " + r.warning());
                }
                if (loading && r.key().equals(key)) {
                    points.clear();
                    points.addAll(r.points());
                    readOnly = r.readOnly();
                    loading = false;
                    labelsStale = true;
                }
            }
        }
        px = game.playerX();
        py = game.playerY();
        pz = game.playerZ();
        if (saveIn > 0 && --saveIn == 0) {
            save(false);
        }
        updateLabels();
    }

    private void leaveWorld() {
        flush();
        points.clear();
        key = null;
        identity = null;
        loading = false;
        readOnly = false;
        labelCount = 0;
    }

    private static String keyOf(GameView game) {
        String server = game.serverAddress();
        if (server != null) {
            String host = HostNames.normalize(server);
            return host == null ? null : "server\u0000" + host;
        }
        String world = game.singleplayerWorld();
        return world == null || world.isEmpty() ? null : "world\u0000" + world;
    }

    /** Rebuilds the label texts only when a point, an option or a rounded distance changed. */
    private void updateLabels() {
        int n = 0;
        for (int i = 0; i < points.size(); i++) {
            Waypoint w = points.get(i);
            if (w.visible() && w.dimension().equals(dimension)) {
                n++;
            }
        }
        if (labels.length < n) {
            labels = new String[n];
            labelIndex = new int[n];
            labelDistance = new int[n];
            labelsStale = true;
        }
        if (n != labelCount) {
            labelsStale = true;
        }
        int j = 0;
        for (int i = 0; i < points.size(); i++) {
            Waypoint w = points.get(i);
            if (!w.visible() || !w.dimension().equals(dimension)) {
                continue;
            }
            int d = (int) Math.round(distance(w));
            if (labelsStale || labelIndex[j] != i || labelDistance[j] != d) {
                labelIndex[j] = i;
                labelDistance[j] = d;
                labels[j] = label(w, d);
            }
            j++;
        }
        for (int k = n; k < labelCount && k < labels.length; k++) {
            labels[k] = null;
        }
        labelCount = n;
        labelsStale = false;
    }

    private String label(Waypoint w, int d) {
        if (showNames && showDistance) {
            return w.name() + " (" + d + " m)";
        }
        if (showNames) {
            return w.name();
        }
        return showDistance ? d + " m" : null;
    }

    private double distance(Waypoint w) {
        double dx = w.x() + 0.5 - px;
        double dy = w.y() + 0.5 - py;
        double dz = w.z() + 0.5 - pz;
        return Math.sqrt(dx * dx + dy * dy + dz * dz);
    }

    /**
     * Draws the markers of this dimension that lie in front of the camera, projected with the frame's camera and field
     * of view. Nothing while inactive, outside a world or with a camera the version cannot describe. Allocation free.
     */
    public void renderMarkers(Canvas c, GameView game) {
        if (!active() || labelCount == 0 || !game.inWorld() || game.cameraDetached()) {
            return;
        }
        double yaw = Math.toRadians(game.cameraYaw());
        double pitch = Math.toRadians(game.cameraPitch());
        double sinYaw = Math.sin(yaw);
        double cosYaw = Math.cos(yaw);
        double sinPitch = Math.sin(pitch);
        double cosPitch = Math.cos(pitch);
        // forward, right and up of the camera (yaw 0 looks to +z, positive pitch looks down)
        double fx = -sinYaw * cosPitch;
        double fy = -sinPitch;
        double fz = cosYaw * cosPitch;
        double rx = -cosYaw;
        double rz = -sinYaw;
        double ux = 0 * fz - rz * fy;
        double uy = rz * fx - rx * fz;
        double uz = rx * fy - 0 * fx;
        int w = c.width();
        int h = c.height();
        double fov = Math.max(1, Math.min(179, game.fovDegrees()));
        double f = (h / 2.0) / Math.tan(Math.toRadians(fov) / 2);
        double cx = game.cameraX();
        double cy = game.cameraY();
        double cz = game.cameraZ();
        int count = labelCount;
        for (int j = 0; j < count; j++) {
            int i = labelIndex[j];
            if (i >= points.size()) {
                continue;
            }
            Waypoint p = points.get(i);
            double dx = p.x() + 0.5 - cx;
            double dy = p.y() + 0.5 - cy;
            double dz = p.z() + 0.5 - cz;
            double depth = dx * fx + dy * fy + dz * fz;
            if (depth <= 0.05) {
                continue;
            }
            double sx = w / 2.0 + f * (dx * rx + dz * rz) / depth;
            double sy = h / 2.0 - f * (dx * ux + dy * uy + dz * uz) / depth;
            if (sx < 0 || sy < 0 || sx > w || sy > h) {
                continue;
            }
            int x = (int) Math.round(sx);
            int y = (int) Math.round(sy);
            c.fill(x - 2, y - 2, x + 2, y + 2, MARKER_COLOR);
            String text = labels[j];
            if (text != null) {
                c.text(text, x - c.textWidth(text) / 2, y - 4 - c.fontHeight(), LABEL_COLOR, true);
            }
        }
    }
}
