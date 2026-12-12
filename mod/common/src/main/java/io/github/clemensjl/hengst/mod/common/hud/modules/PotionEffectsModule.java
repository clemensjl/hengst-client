package io.github.clemensjl.hengst.mod.common.hud.modules;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.hud.HudModule;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import java.util.Arrays;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * The player's active effects (feature 5): one row per effect, sorted by time left (shortest first, effects without
 * end last, equal times by name). {@code style} {@code full}: the effect icon (18 x 18), the name with the level, the
 * time left; {@code compact}: icon and time. The level is a roman numeral from II to X (level I shows none), above X
 * a number. The time is "m:ss", from one hour "h:mm:ss"; an effect without end shows "∞" on the modern versions and
 * "**:**" on 1.8.9, as the game's own inventory does. {@code hide_vanilla} (modern versions only) asks the adapter to
 * hide the game's effect icons while the module runs, see {@link #hidesVanilla}. Nothing active: size 0.
 *
 * <p>The vanilla information only: what the inventory screen shows anyway. Effects are opaque handles compared by
 * reference. A name is asked from the game (which may allocate) only for a handle that was not shown in the last tick
 * or whose level changed; a time text is built only when its shown second changes. Render and size allocate nothing.
 */
public final class PotionEffectsModule extends HudModule {
    private static final OptionSpec STYLE = OptionSpec.choice("style", "full", "full", "compact");
    private static final OptionSpec HIDE_VANILLA = OptionSpec.toggle("hide_vanilla", true);
    private static final List<OptionSpec> ALL_OPTIONS = Collections.unmodifiableList(Arrays.asList(STYLE, HIDE_VANILLA));
    private static final List<OptionSpec> LEGACY_OPTIONS = Collections.singletonList(STYLE);
    private static final int COMPACT = 1;

    static final int PAD = 2;
    static final int ROW = Canvas.EFFECT_ICON_SIZE;
    static final int ICON_GAP = 2;
    static final int TIME_GAP = 4;
    private static final int BACKGROUND = 0x6F000000;
    private static final String[] ROMAN = {"", "", " II", " III", " IV", " V", " VI", " VII", " VIII", " IX", " X"};
    private static final int NO_SECOND = Integer.MIN_VALUE;
    private static final int INFINITE = -1;

    // Entries of the last tick, in the game's order; a second set of arrays is filled on a change and swapped in.
    private Object[] handle = new Object[8];
    private int[] amplifier = new int[8];
    private String[] name = new String[8];
    private int[] nameWidth = new int[8];
    private int[] ticks = new int[8];
    private int[] second = new int[8];
    private String[] time = new String[8];
    private int[] timeWidth = new int[8];
    private Object[] nHandle = new Object[8];
    private int[] nAmplifier = new int[8];
    private String[] nName = new String[8];
    private int[] nNameWidth = new int[8];
    private int[] nTicks = new int[8];
    private int[] nSecond = new int[8];
    private String[] nTime = new String[8];
    private int[] nTimeWidth = new int[8];
    private int count;
    // Drawing order: indexes into the entry arrays.
    private int[] order = new int[8];

    private final StringBuilder sb = new StringBuilder(32);
    private boolean compact;
    private boolean legacy;

    public PotionEffectsModule() {
        super("potion_effects", 5, EnumSet.of(GameVersion.V1_8_9, GameVersion.V1_21_11, GameVersion.V26_3));
    }

    @Override
    public Anchor defaultAnchor() {
        return Anchor.MIDDLE_LEFT;
    }

    @Override
    public int defaultOffsetX() {
        return 2;
    }

    /**
     * Three rows (58 px) centred on the left edge start at y 108 on a 320 x 240 screen: below the widest lines of the
     * right column (server address and memory, which reach far left) and above the keystrokes with mouse and space bar.
     */
    @Override
    public int defaultOffsetY() {
        return 17;
    }

    /** Every option the module knows; the settings screen shows {@link #options(GameVersion)}. */
    @Override
    public List<OptionSpec> options() {
        return ALL_OPTIONS;
    }

    /** {@code hide_vanilla} only where the game draws effect icons on the HUD (not on 1.8.9). */
    @Override
    public List<OptionSpec> options(GameVersion v) {
        return v == GameVersion.V1_8_9 ? LEGACY_OPTIONS : ALL_OPTIONS;
    }

    /** Whether the game's own effect icons should be hidden, for a running module with this config. Allocation free. */
    public boolean hidesVanilla(ModuleConfig cfg, GameVersion v) {
        return v != GameVersion.V1_8_9 && cfg.bool(HIDE_VANILLA);
    }

    @Override
    public void onLanguageChanged() {
        Arrays.fill(nameWidth, -1);
        Arrays.fill(timeWidth, -1);
    }

    @Override
    public void tick(HudContext ctx, ModuleConfig cfg) {
        compact = cfg.choice(STYLE) == COMPACT;
        legacy = ctx.platform().version() == GameVersion.V1_8_9;
        if (!ctx.platform().game().inWorld()) {
            if (count > 0) {
                Arrays.fill(handle, null); // no handle is kept beyond the tick it was read in
                count = 0;
            }
            return;
        }
        ItemView items = ctx.platform().items();
        int n = items.effectCount();
        if (n < 0) {
            n = 0;
        }
        if (n > handle.length) {
            grow(n);
        }
        if (!sameSet(items, n)) {
            rebuildSet(items, n);
        }
        for (int i = 0; i < n; i++) {
            int t = items.effectTicksLeft(handle[i]);
            int a = items.effectAmplifier(handle[i]);
            ticks[i] = t;
            if (a != amplifier[i]) {
                amplifier[i] = a;
                name[i] = buildName(items.effectName(handle[i]), a);
                nameWidth[i] = -1;
            }
            int s = t < 0 ? INFINITE : t / 20;
            if (s != second[i]) {
                second[i] = s;
                time[i] = s == INFINITE ? (legacy ? "**:**" : "∞") : buildTime(s);
                timeWidth[i] = -1;
            }
        }
        sort(n);
    }

    /** True when the game reports exactly the handles of the last tick (any order). Allocation free. */
    private boolean sameSet(ItemView items, int n) {
        if (n != count) {
            return false;
        }
        for (int i = 0; i < n; i++) {
            Object h = items.effect(i);
            if (indexOf(handle, count, h) < 0) {
                return false;
            }
        }
        return true;
    }

    /** Takes over the entries of handles that stay, names the new ones, then swaps the arrays in. */
    private void rebuildSet(ItemView items, int n) {
        for (int i = 0; i < n; i++) {
            Object h = items.effect(i);
            int old = indexOf(handle, count, h);
            nHandle[i] = h;
            if (old >= 0) {
                nAmplifier[i] = amplifier[old];
                nName[i] = name[old];
                nNameWidth[i] = nameWidth[old];
                nTicks[i] = ticks[old];
                nSecond[i] = second[old];
                nTime[i] = time[old];
                nTimeWidth[i] = timeWidth[old];
            } else {
                int a = items.effectAmplifier(h);
                nAmplifier[i] = a;
                nName[i] = buildName(items.effectName(h), a);
                nNameWidth[i] = -1;
                nTicks[i] = 0;
                nSecond[i] = NO_SECOND;
                nTime[i] = "";
                nTimeWidth[i] = -1;
            }
        }
        Object[] oh = handle; handle = nHandle; nHandle = oh;
        int[] oa = amplifier; amplifier = nAmplifier; nAmplifier = oa;
        String[] on = name; name = nName; nName = on;
        int[] onw = nameWidth; nameWidth = nNameWidth; nNameWidth = onw;
        int[] ot = ticks; ticks = nTicks; nTicks = ot;
        int[] os = second; second = nSecond; nSecond = os;
        String[] otx = time; time = nTime; nTime = otx;
        int[] otw = timeWidth; timeWidth = nTimeWidth; nTimeWidth = otw;
        Arrays.fill(nHandle, null); // the old handles: none is kept beyond the tick it was read in
        count = n;
    }

    private static int indexOf(Object[] a, int n, Object h) {
        for (int i = 0; i < n; i++) {
            if (a[i] == h) {
                return i;
            }
        }
        return -1;
    }

    /** Insertion sort of the drawing order: time left ascending, without end last, then by name. Allocation free. */
    private void sort(int n) {
        int[] o = order;
        for (int i = 0; i < n; i++) {
            o[i] = i;
        }
        for (int i = 1; i < n; i++) {
            int k = o[i];
            int j = i - 1;
            while (j >= 0 && before(k, o[j])) {
                o[j + 1] = o[j];
                j--;
            }
            o[j + 1] = k;
        }
    }

    private boolean before(int a, int b) {
        long ta = ticks[a] < 0 ? Long.MAX_VALUE : ticks[a];
        long tb = ticks[b] < 0 ? Long.MAX_VALUE : ticks[b];
        if (ta != tb) {
            return ta < tb;
        }
        return name[a].compareTo(name[b]) < 0;
    }

    private String buildName(String base, int amp) {
        String n = base == null ? "" : base;
        int level = amp + 1;
        if (level <= 1) {
            return n;
        }
        StringBuilder b = sb;
        b.setLength(0);
        b.append(n);
        if (level < ROMAN.length) {
            b.append(ROMAN[level]);
        } else {
            b.append(' ').append(level);
        }
        return b.toString();
    }

    private String buildTime(int s) {
        StringBuilder b = sb;
        b.setLength(0);
        int h = s / 3600;
        int m = (s / 60) % 60;
        int sec = s % 60;
        if (h > 0) {
            b.append(h).append(':');
            if (m < 10) {
                b.append('0');
            }
        }
        b.append(m).append(':');
        if (sec < 10) {
            b.append('0');
        }
        b.append(sec);
        return b.toString();
    }

    private void grow(int n) {
        int cap = Math.max(n, handle.length * 2);
        handle = Arrays.copyOf(handle, cap);
        amplifier = Arrays.copyOf(amplifier, cap);
        name = Arrays.copyOf(name, cap);
        nameWidth = Arrays.copyOf(nameWidth, cap);
        ticks = Arrays.copyOf(ticks, cap);
        second = Arrays.copyOf(second, cap);
        time = Arrays.copyOf(time, cap);
        timeWidth = Arrays.copyOf(timeWidth, cap);
        nHandle = new Object[cap];
        nAmplifier = new int[cap];
        nName = new String[cap];
        nNameWidth = new int[cap];
        nTicks = new int[cap];
        nSecond = new int[cap];
        nTime = new String[cap];
        nTimeWidth = new int[cap];
        order = new int[cap];
    }

    private int nameWidth(Canvas c, int i) {
        if (nameWidth[i] < 0) {
            nameWidth[i] = c.textWidth(name[i]);
        }
        return nameWidth[i];
    }

    private int timeWidth(Canvas c, int i) {
        if (timeWidth[i] < 0) {
            timeWidth[i] = c.textWidth(time[i]);
        }
        return timeWidth[i];
    }

    private int rowWidth(Canvas c, int i) {
        int w = ROW + ICON_GAP + timeWidth(c, i);
        if (!compact && !name[i].isEmpty()) {
            w += nameWidth(c, i) + TIME_GAP;
        }
        return w;
    }

    @Override
    public int width(Canvas c, ModuleConfig cfg) {
        int n = count;
        if (n == 0) {
            return 0;
        }
        int w = 0;
        for (int i = 0; i < n; i++) {
            w = Math.max(w, rowWidth(c, i));
        }
        return w + 2 * PAD;
    }

    @Override
    public int height(Canvas c, ModuleConfig cfg) {
        return count == 0 ? 0 : count * ROW + 2 * PAD;
    }

    @Override
    public void render(Canvas c, ModuleConfig cfg, HudContext ctx) {
        int n = count;
        if (n == 0) {
            return;
        }
        if (cfg.background()) {
            c.fill(0, 0, width(c, cfg), height(c, cfg), BACKGROUND);
        }
        int color = cfg.textColor();
        boolean shadow = cfg.shadow();
        int textY = (ROW - c.fontHeight()) / 2;
        int y = PAD;
        for (int r = 0; r < n; r++) {
            int i = order[r];
            c.effectIcon(handle[i], PAD, y);
            int x = PAD + ROW + ICON_GAP;
            if (!compact && !name[i].isEmpty()) {
                c.text(name[i], x, y + textY, color, shadow);
                x += nameWidth(c, i) + TIME_GAP;
            }
            c.text(time[i], x, y + textY, color, shadow);
            y += ROW;
        }
    }

    /** Number of rows drawn (for tests). */
    public int rowCount() {
        return count;
    }

    /** Name with level of a drawn row in drawing order; "" in the compact style (for tests). */
    public String rowName(int row) {
        return compact ? "" : name[order[row]];
    }

    /** Time text of a drawn row in drawing order (for tests). */
    public String rowTime(int row) {
        return time[order[row]];
    }
}
