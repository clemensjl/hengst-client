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
import java.util.EnumSet;
import java.util.List;

/**
 * The worn armour with its durability (feature 4): one row per occupied slot in the order head, chest, legs, feet,
 * with {@code held_item} also the main hand. A row is the item (16 x 16) and its text: for a damageable item the
 * durability in the chosen style ({@code remaining} "123", {@code percent} "45%" rounded down, {@code remaining_max}
 * "123/363", {@code none} no text), otherwise the count when it is above 1. With {@code color_by_durability} the text
 * turns yellow below half and red below a quarter of the durability; the number stays the carrier. Rows stack
 * vertically or side by side ({@code layout}). Nothing equipped: size 0.
 *
 * <p>The vanilla information only: what the inventory screen shows anyway. Texts are built in the tick and only when
 * a slot's stack (by reference), damage, durability, count or the style changed: one String per change. Render and
 * size allocate nothing.
 */
public final class ArmorModule extends HudModule {
    private static final OptionSpec DURABILITY =
            OptionSpec.choice("durability", "remaining", "remaining", "percent", "remaining_max", "none");
    private static final OptionSpec LAYOUT = OptionSpec.choice("layout", "vertical", "vertical", "horizontal");
    private static final OptionSpec COLOR_BY_DURABILITY = OptionSpec.toggle("color_by_durability", true);
    private static final OptionSpec HELD_ITEM = OptionSpec.toggle("held_item", false);
    private static final List<OptionSpec> OPTIONS =
            Arrays.asList(DURABILITY, LAYOUT, COLOR_BY_DURABILITY, HELD_ITEM);

    private static final int REMAINING = 0;
    private static final int PERCENT = 1;
    private static final int REMAINING_MAX = 2;
    private static final int HORIZONTAL = 1;

    static final int PAD = 2;
    static final int ROW = Canvas.ITEM_SIZE;
    static final int TEXT_GAP = 2;
    static final int ROW_GAP = 4;
    private static final int BACKGROUND = 0x6F000000;
    private static final int YELLOW = 0xFFFFFF55;
    private static final int RED = 0xFFFF5555;
    private static final int NORMAL = 0;
    private static final int LOW = 1;
    private static final int CRITICAL = 2;

    // Slot 0..3 armour (ItemView.HEAD..FEET), 4 the main hand. What was read and built for each.
    private static final int SLOTS = 5;
    private static final int MAIN_HAND = 4;
    private final Object[] stack = new Object[SLOTS];
    private final int[] damage = new int[SLOTS];
    private final int[] maxDamage = new int[SLOTS];
    private final int[] count = new int[SLOTS];
    private final String[] text = new String[SLOTS];
    private final int[] level = new int[SLOTS];
    private final int[] textWidth = new int[SLOTS];
    // Visible rows in drawing order: indexes into the slot arrays.
    private final int[] rows = new int[SLOTS];
    private int rowCount;
    private final StringBuilder sb = new StringBuilder(16);

    private int style = -1;
    private boolean horizontal;
    private boolean colorByDurability = true;

    public ArmorModule() {
        super("armor", 4, EnumSet.of(GameVersion.V1_8_9, GameVersion.V1_21_11, GameVersion.V26_3));
        Arrays.fill(text, "");
        Arrays.fill(textWidth, -1);
    }

    @Override
    public Anchor defaultAnchor() {
        return Anchor.BOTTOM_RIGHT;
    }

    @Override
    public int defaultOffsetX() {
        return -2;
    }

    @Override
    public int defaultOffsetY() {
        return -2;
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void onLanguageChanged() {
        Arrays.fill(textWidth, -1);
    }

    @Override
    public void tick(HudContext ctx, ModuleConfig cfg) {
        int newStyle = cfg.choice(DURABILITY);
        boolean restyle = newStyle != style;
        style = newStyle;
        horizontal = cfg.choice(LAYOUT) == HORIZONTAL;
        colorByDurability = cfg.bool(COLOR_BY_DURABILITY);
        boolean held = cfg.bool(HELD_ITEM);
        boolean inWorld = ctx.platform().game().inWorld();
        ItemView items = ctx.platform().items();
        int n = 0;
        for (int slot = 0; slot < SLOTS; slot++) {
            Object s = null;
            if (inWorld) {
                s = slot < MAIN_HAND ? items.armor(slot) : held ? items.mainHand() : null;
            }
            if (s == null) {
                stack[slot] = null;
                continue;
            }
            int d = items.damage(s);
            int max = items.maxDamage(s);
            int c = items.count(s);
            if (restyle || s != stack[slot] || d != damage[slot] || max != maxDamage[slot] || c != count[slot]) {
                stack[slot] = s;
                damage[slot] = d;
                maxDamage[slot] = max;
                count[slot] = c;
                build(slot);
            }
            rows[n++] = slot;
        }
        rowCount = n;
    }

    /** The text and colour level of one slot. One String at most. */
    private void build(int slot) {
        int max = maxDamage[slot];
        String t = "";
        int lvl = NORMAL;
        if (max > 0) {
            int left = Math.max(0, max - damage[slot]);
            if (left * 4L < max) {
                lvl = CRITICAL;
            } else if (left * 2L < max) {
                lvl = LOW;
            }
            StringBuilder b = sb;
            b.setLength(0);
            if (style == REMAINING) {
                b.append(left);
            } else if (style == PERCENT) {
                b.append(left * 100L / max).append('%');
            } else if (style == REMAINING_MAX) {
                b.append(left).append('/').append(max);
            }
            if (b.length() > 0) {
                t = b.toString();
            }
        } else if (count[slot] > 1) {
            t = Integer.toString(count[slot]);
        }
        if (!t.equals(text[slot])) {
            text[slot] = t;
            textWidth[slot] = -1;
        }
        level[slot] = lvl;
    }

    /** Width of one row: the item, and the text after a gap when there is one. Measures once per text. */
    private int rowWidth(Canvas c, int slot) {
        String t = text[slot];
        if (t.isEmpty()) {
            return ROW;
        }
        if (textWidth[slot] < 0) {
            textWidth[slot] = c.textWidth(t);
        }
        return ROW + TEXT_GAP + textWidth[slot];
    }

    @Override
    public int width(Canvas c, ModuleConfig cfg) {
        int n = rowCount;
        if (n == 0) {
            return 0;
        }
        int w = 0;
        for (int i = 0; i < n; i++) {
            int rw = rowWidth(c, rows[i]);
            if (horizontal) {
                w += rw + (i > 0 ? ROW_GAP : 0);
            } else if (rw > w) {
                w = rw;
            }
        }
        return w + 2 * PAD;
    }

    @Override
    public int height(Canvas c, ModuleConfig cfg) {
        int n = rowCount;
        if (n == 0) {
            return 0;
        }
        return (horizontal ? ROW : n * ROW) + 2 * PAD;
    }

    @Override
    public void render(Canvas c, ModuleConfig cfg, HudContext ctx) {
        int n = rowCount;
        if (n == 0) {
            return;
        }
        if (cfg.background()) {
            c.fill(0, 0, width(c, cfg), height(c, cfg), BACKGROUND);
        }
        int x = PAD;
        int y = PAD;
        int textY = (ROW - c.fontHeight()) / 2;
        for (int i = 0; i < n; i++) {
            int slot = rows[i];
            c.item(stack[slot], x, y);
            String t = text[slot];
            if (!t.isEmpty()) {
                c.text(t, x + ROW + TEXT_GAP, y + textY, color(slot, cfg), cfg.shadow());
            }
            if (horizontal) {
                x += rowWidth(c, slot) + ROW_GAP;
            } else {
                y += ROW;
            }
        }
    }

    private int color(int slot, ModuleConfig cfg) {
        if (colorByDurability) {
            if (level[slot] == CRITICAL) {
                return RED;
            }
            if (level[slot] == LOW) {
                return YELLOW;
            }
        }
        return cfg.textColor();
    }

    /** Number of rows drawn (for tests). */
    public int rowCount() {
        return rowCount;
    }

    /** The text of a drawn row, "" for none (for tests). */
    public String rowText(int row) {
        return text[rows[row]];
    }

    /** The stack handle of a drawn row (for tests). */
    public Object rowStack(int row) {
        return stack[rows[row]];
    }
}
