package io.github.clemensjl.hengst.mod.common.hud.modules;

import io.github.clemensjl.hengst.mod.common.I18n;
import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.hud.TextHudModule;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.ItemView;
import java.util.Arrays;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * Item counter (feature 14): one line "Arrows: 64  Potions: 3  Totems: 1" with the items of each kind in the whole
 * inventory ({@link ItemView#inventoryCount}). Each kind has its own switch; totems exist from 1.11 on, so 1.8.9 offers
 * no totem switch and never shows them. {@code hide_zero} (on) leaves out kinds with 0; nothing to show: size 0.
 *
 * <p>The inventory is read every 10 ticks (twice a second), and at once after a configuration or language change.
 * The text is built only when a shown count, a switch or the language changed: one String per change.
 */
public final class ItemCounterModule extends TextHudModule {
    private static final OptionSpec ARROWS = OptionSpec.toggle("arrows", true);
    private static final OptionSpec POTIONS = OptionSpec.toggle("potions", true);
    private static final OptionSpec TOTEMS = OptionSpec.toggle("totems", true);
    private static final OptionSpec HIDE_ZERO = OptionSpec.toggle("hide_zero", true);
    private static final List<OptionSpec> OPTIONS =
            Collections.unmodifiableList(Arrays.asList(ARROWS, POTIONS, TOTEMS, HIDE_ZERO));
    private static final List<OptionSpec> OPTIONS_WITHOUT_TOTEMS =
            Collections.unmodifiableList(Arrays.asList(ARROWS, POTIONS, HIDE_ZERO));
    private static final String[] LABEL_KEYS = {
        "hengst.text.item_counter.arrows", "hengst.text.item_counter.potions", "hengst.text.item_counter.totems"
    };
    static final int READ_EVERY_TICKS = 10;
    private static final int KINDS = 3;
    private static final String SEPARATOR = "  ";

    private final StringBuilder sb = new StringBuilder(64);
    private final int[] counts = new int[KINDS];
    private final boolean[] wanted = new boolean[KINDS];
    private final boolean[] builtWanted = new boolean[KINDS];
    private final int[] builtCounts = new int[KINDS];
    private boolean builtHideZero;
    private boolean builtInWorld;
    private int builtGeneration = -1;
    private boolean built;
    private int countdown;

    public ItemCounterModule() {
        super("item_counter", 14, EnumSet.of(GameVersion.V1_8_9, GameVersion.V1_21_11, GameVersion.V26_3));
    }

    @Override
    public Anchor defaultAnchor() {
        return Anchor.TOP_RIGHT;
    }

    @Override
    public int defaultOffsetX() {
        return -2;
    }

    @Override
    public int defaultOffsetY() {
        return 136;
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    /** 1.8.9 has no totems, so no totem switch there (its stored value stays). */
    @Override
    public List<OptionSpec> options(GameVersion v) {
        return v == GameVersion.V1_8_9 ? OPTIONS_WITHOUT_TOTEMS : OPTIONS;
    }

    /** Any configuration pass reads the inventory again in the next tick. */
    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        countdown = 0;
    }

    @Override
    public void tick(HudContext ctx, ModuleConfig cfg) {
        boolean inWorld = ctx.platform().game().inWorld();
        boolean hideZero = cfg.bool(HIDE_ZERO);
        boolean changed = !built || inWorld != builtInWorld || hideZero != builtHideZero
                || ctx.languageGeneration() != builtGeneration;
        wanted[ItemView.ARROWS] = cfg.bool(ARROWS);
        wanted[ItemView.POTIONS] = cfg.bool(POTIONS);
        wanted[ItemView.TOTEMS] = cfg.bool(TOTEMS) && ctx.platform().version() != GameVersion.V1_8_9;
        for (int k = 0; k < KINDS; k++) {
            if (wanted[k] != builtWanted[k]) {
                changed = true;
                countdown = 0;
            }
        }
        if (changed) {
            countdown = 0;
        }
        if (inWorld && countdown == 0) {
            ItemView items = ctx.platform().items();
            for (int k = 0; k < KINDS; k++) {
                counts[k] = wanted[k] ? items.inventoryCount(k) : 0;
            }
            countdown = READ_EVERY_TICKS;
        }
        if (countdown > 0) {
            countdown--;
        }
        for (int k = 0; k < KINDS && !changed; k++) {
            changed = counts[k] != builtCounts[k];
        }
        if (!changed) {
            return;
        }
        built = true;
        builtInWorld = inWorld;
        builtHideZero = hideZero;
        builtGeneration = ctx.languageGeneration();
        System.arraycopy(wanted, 0, builtWanted, 0, KINDS);
        System.arraycopy(counts, 0, builtCounts, 0, KINDS);
        if (!inWorld) {
            setText("");
            return;
        }
        I18n i18n = ctx.i18n();
        sb.setLength(0);
        for (int k = 0; k < KINDS; k++) {
            if (!wanted[k] || (hideZero && counts[k] == 0)) {
                continue;
            }
            if (sb.length() > 0) {
                sb.append(SEPARATOR);
            }
            sb.append(i18n.get(LABEL_KEYS[k])).append(": ").append(counts[k]);
        }
        setText(sb.length() == 0 ? "" : sb.toString());
    }
}
