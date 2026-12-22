package io.github.clemensjl.hengst.mod.common.hud.modules;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.hud.HudContext;
import io.github.clemensjl.hengst.mod.common.hud.TextHudModule;
import io.github.clemensjl.hengst.mod.common.layout.Anchor;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;

/**
 * The top active resource pack (feature 16), without the game's default pack: "Pack: Faithful", with
 * {@code show_count} and more than one pack "Pack: Faithful (+2)". No pack, or outside a world: empty, no size.
 * Format codes (the section sign and the code letter after it) are removed, and a name longer than 40 chars is cut to
 * the first 19, "..", and the last 19, never inside a surrogate pair. The pack names are read only when
 * {@link GameView#resourcePackGeneration()} changed (the game reloaded its resources), never polled; the text is
 * rebuilt only then or when the option changes: one String per change.
 */
public final class ResourcePackModule extends TextHudModule {
    private static final OptionSpec SHOW_COUNT = OptionSpec.toggle("show_count", true);
    private static final List<OptionSpec> OPTIONS = Collections.singletonList(SHOW_COUNT);
    private static final String PREFIX = "Pack: ";
    private static final int MAX_CHARS = 40;
    private static final int HEAD = 19;
    private static final int TAIL = 19;
    private static final char SECTION_SIGN = '§';

    private final StringBuilder sb = new StringBuilder(128);
    private boolean read;
    private long generation;
    private String top;
    private int count;
    private int builtShowCount = -1;
    private boolean shown;

    public ResourcePackModule() {
        super("resource_pack", 16, EnumSet.of(GameVersion.V1_8_9, GameVersion.V1_21_11, GameVersion.V26_3));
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
        return 108;
    }

    @Override
    public List<OptionSpec> options() {
        return OPTIONS;
    }

    @Override
    public void tick(HudContext ctx, ModuleConfig cfg) {
        GameView game = ctx.platform().game();
        if (!game.inWorld()) {
            shown = false;
            setText("");
            return;
        }
        boolean changed = !shown;
        long g = game.resourcePackGeneration();
        if (!read || g != generation) {
            read = true;
            generation = g;
            List<String> names = game.resourcePackNames();
            count = names == null ? 0 : names.size();
            top = count == 0 ? null : names.get(0);
            changed = true;
        }
        int showCount = cfg.bool(SHOW_COUNT) ? 1 : 0;
        if (showCount != builtShowCount) {
            builtShowCount = showCount;
            changed = true;
        }
        if (!changed) {
            return;
        }
        shown = true;
        setText(build(showCount == 1));
    }

    /** The shown text, built in the reused builder: exactly one String per change. */
    private String build(boolean showCount) {
        if (top == null) {
            return "";
        }
        StringBuilder b = sb;
        b.setLength(0);
        String raw = top;
        for (int i = 0; i < raw.length(); i++) {
            char c = raw.charAt(i);
            if (c == SECTION_SIGN) {
                i++; // the code letter after the sign goes with it
            } else {
                b.append(c);
            }
        }
        int len = b.length();
        if (len == 0) {
            return "";
        }
        if (len > MAX_CHARS) {
            int head = HEAD;
            if (Character.isHighSurrogate(b.charAt(head - 1)) && Character.isLowSurrogate(b.charAt(head))) {
                head--;
            }
            int tailStart = len - TAIL;
            if (Character.isHighSurrogate(b.charAt(tailStart - 1)) && Character.isLowSurrogate(b.charAt(tailStart))) {
                tailStart++;
            }
            b.replace(head, tailStart, "..");
        }
        b.insert(0, PREFIX);
        if (showCount && count > 1) {
            b.append(" (+").append(count - 1).append(')');
        }
        return b.toString();
    }
}
