package io.github.clemensjl.hengst.mod.common.hud.modules;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.hud.HudModule;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import java.util.EnumSet;

/**
 * Item cooldowns (feature 22, 1.21.11 and 26.3 only: 1.8.9 has no item cooldowns). One entry per item in the hotbar
 * or the off hand that is on cooldown (ender pearl, chorus fruit, shield after an axe hit, wind charge and so on):
 * the item (16 x 16) and the whole seconds left, rounded up. Entries side by side in slot order, at most
 * {@link #MAX_ENTRIES}. The game itself only greys the hotbar slot; the module shows the same cooldown as a number.
 * Nothing on cooldown: size 0.
 *
 * <p>Read every tick through {@link ItemView#cooldownCount}. The seconds texts come from a cache filled once per
 * value (one String per second value ever shown, at most 1000), so a cooldown counting down allocates nothing after
 * its first pass. Render and size allocate nothing.
 */
public final class CooldownsModule extends HudModule {
    static final int MAX_ENTRIES = 10;
    static final int PAD = 2;
    static final int ROW = Canvas.ITEM_SIZE;
    static final int TEXT_GAP = 2;
    static final int ENTRY_GAP = 4;
    private static final int MAX_SECONDS = 999;
    private static final String OVER = "999+";
    private static final int BACKGROUND = 0x6F000000;

    private final String[] secondsText = new String[MAX_SECONDS + 1];
    private final Object[] stacks = new Object[MAX_ENTRIES];
    private final String[] texts = new String[MAX_ENTRIES];
    private final int[] textWidths = new int[MAX_ENTRIES];
    private int count;

    public CooldownsModule() {
        super("cooldowns", 22, EnumSet.of(GameVersion.V1_21_11, GameVersion.V26_3));
    }

    /**
     * Centred above the game's status bars: at the smallest GUI (240 high) the row ends at y 187, above the armour
     * icons (y 191) and below the potion effects' worst case (y 166).
     */
    @Override
    public Anchor defaultAnchor() {
        return Anchor.BOTTOM_CENTER;
    }

    @Override
    public int defaultOffsetX() {
        return 0;
    }

    @Override
    public int defaultOffsetY() {
        return -53;
    }

    @Override
    public void onLanguageChanged() {
        for (int i = 0; i < MAX_ENTRIES; i++) {
            textWidths[i] = -1;
        }
    }

    @Override
    public void tick(HudContext ctx, ModuleConfig cfg) {
        if (!ctx.platform().game().inWorld()) {
            clear();
            return;
        }
        ItemView items = ctx.platform().items();
        int n = Math.min(items.cooldownCount(), MAX_ENTRIES);
        for (int i = 0; i < n; i++) {
            stacks[i] = items.cooldownStack(i);
            String t = seconds(items.cooldownTicksLeft(i));
            if (t != texts[i]) {
                texts[i] = t;
                textWidths[i] = -1;
            }
        }
        for (int i = n; i < count; i++) {
            stacks[i] = null;
        }
        count = n;
    }

    private void clear() {
        for (int i = 0; i < count; i++) {
            stacks[i] = null;
        }
        count = 0;
    }

    /** Whole seconds left, rounded up, from the cache. */
    private String seconds(int ticks) {
        int s = ticks <= 0 ? 0 : (ticks + 19) / 20;
        if (s > MAX_SECONDS) {
            return OVER;
        }
        String t = secondsText[s];
        if (t == null) {
            t = Integer.toString(s);
            secondsText[s] = t;
        }
        return t;
    }

    private int entryWidth(Canvas c, int i) {
        if (textWidths[i] < 0) {
            textWidths[i] = c.textWidth(texts[i]);
        }
        return ROW + TEXT_GAP + textWidths[i];
    }

    @Override
    public int width(Canvas c, ModuleConfig cfg) {
        int n = count;
        if (n == 0) {
            return 0;
        }
        int w = 0;
        for (int i = 0; i < n; i++) {
            w += entryWidth(c, i) + (i > 0 ? ENTRY_GAP : 0);
        }
        return w + 2 * PAD;
    }

    @Override
    public int height(Canvas c, ModuleConfig cfg) {
        return count == 0 ? 0 : ROW + 2 * PAD;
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
        int x = PAD;
        int textY = PAD + (ROW - c.fontHeight()) / 2;
        for (int i = 0; i < n; i++) {
            c.item(stacks[i], x, PAD);
            c.text(texts[i], x + ROW + TEXT_GAP, textY, cfg.textColor(), cfg.shadow());
            x += entryWidth(c, i) + ENTRY_GAP;
        }
    }

    /** Number of entries shown (for tests). */
    public int entryCount() {
        return count;
    }

    /** The seconds text of an entry (for tests). */
    public String entryText(int i) {
        return texts[i];
    }
}
