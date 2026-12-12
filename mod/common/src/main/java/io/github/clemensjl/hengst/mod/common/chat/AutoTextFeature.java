package io.github.clemensjl.hengst.mod.common.chat;

import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.feature.DefaultKey;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.FeatureState;
import io.github.clemensjl.hengst.mod.common.feature.KeySpec;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import java.util.Arrays;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;
import java.util.function.Predicate;

/**
 * AutoGG and auto-text keys (feature 46): the only chat messages the mod ever sends.
 *
 * <ul>
 *   <li>What is sent is always one of the player's own option texts ({@code autogg_text}, {@code text_1} to
 *       {@code text_3}), cleaned by {@link ChatText#clean} to at most {@link #MAX_SEND} characters. A received line
 *       only decides whether AutoGG fires; nothing of it is ever sent.</li>
 *   <li>Never a command: a text that starts with a slash, also behind spaces, Unicode spaces or invisible characters
 *       and as the full-width slash, is not sent ({@link ChatText#looksLikeCommand}).</li>
 *   <li>At most one message per {@link #MIN_INTERVAL_NANOS} (3 s) across AutoGG and keys; AutoGG fires at most once
 *       per {@link #AUTOGG_COOLDOWN_NANOS}.</li>
 *   <li>AutoGG is off by default, needs a listed server ({@link AutoGgTriggers}) and a line that starts with one of its
 *       triggers. The keys are unbound by default.</li>
 *   <li>Lockable per server (spec 9): while locked, switched off or unsupported nothing is sent.</li>
 * </ul>
 * Client thread.
 */
public final class AutoTextFeature extends Feature {
    public static final int NUMBER = 46;
    /** The longest message the mod sends. */
    public static final int MAX_SEND = 100;
    public static final long MIN_INTERVAL_NANOS = 3_000_000_000L;
    public static final long AUTOGG_COOLDOWN_NANOS = 10_000_000_000L;

    static final OptionSpec AUTOGG = OptionSpec.toggle("autogg", false);
    static final OptionSpec AUTOGG_TEXT = OptionSpec.text("autogg_text", "gg", MAX_SEND);
    static final OptionSpec[] TEXTS = {
        OptionSpec.text("text_1", "", MAX_SEND), OptionSpec.text("text_2", "", MAX_SEND),
        OptionSpec.text("text_3", "", MAX_SEND)
    };
    private static final List<OptionSpec> OPTIONS =
            Collections.unmodifiableList(Arrays.asList(AUTOGG, AUTOGG_TEXT, TEXTS[0], TEXTS[1], TEXTS[2]));
    private static final List<KeySpec> KEYS = Collections.unmodifiableList(Arrays.asList(
            new KeySpec("auto_text.1", DefaultKey.NONE, KeySpec.Mode.PRESS),
            new KeySpec("auto_text.2", DefaultKey.NONE, KeySpec.Mode.PRESS),
            new KeySpec("auto_text.3", DefaultKey.NONE, KeySpec.Mode.PRESS)));

    private Predicate<String> output;
    private AutoGgTriggers triggers = AutoGgTriggers.none();
    private boolean autogg;
    private String autoggText = "gg";
    private final String[] texts = {"", "", ""};
    private boolean sentOnce;
    private long lastSent;
    private boolean autoggOnce;
    private long lastAutogg;

    public AutoTextFeature() {
        super("auto_text", NUMBER, FeatureGroup.COMFORT, EnumSet.allOf(GameVersion.class));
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
        return "hengst.hint.auto_text";
    }

    /** Where messages go: the platform's chat in the game (true if the game took it). Null sends nothing. */
    public void setOutput(Predicate<String> output) {
        this.output = output;
    }

    public void setTriggers(AutoGgTriggers triggers) {
        this.triggers = triggers == null ? AutoGgTriggers.none() : triggers;
    }

    @Override
    public void onConfigChanged(ModuleConfig cfg) {
        autogg = cfg.bool(AUTOGG);
        autoggText = AUTOGG_TEXT.coerceText(cfg.option(AUTOGG_TEXT));
        for (int i = 0; i < texts.length; i++) {
            texts[i] = TEXTS[i].coerceText(cfg.option(TEXTS[i]));
        }
    }

    public boolean active() {
        return FeatureState.on(NUMBER);
    }

    /** A press of key 0 to 2 sends that text. */
    @Override
    public void onKey(int key, boolean down, long nowNanos) {
        if (down && key >= 0 && key < texts.length && active()) {
            send(texts[key], nowNanos);
        }
    }

    /**
     * A chat line from the server (the adapters pass system lines only where the game tells them apart). Sends the
     * AutoGG text if AutoGG is on, the server lists a trigger the line starts with and the cooldown is over.
     * True if a message was sent.
     */
    public boolean onServerLine(String line, String server, long nowNanos) {
        if (!autogg || line == null || server == null || !active()) {
            return false;
        }
        if (autoggOnce && nowNanos - lastAutogg < AUTOGG_COOLDOWN_NANOS) {
            return false;
        }
        if (!triggers.matches(server, line)) {
            return false;
        }
        if (!send(autoggText, nowNanos)) {
            return false;
        }
        autoggOnce = true;
        lastAutogg = nowNanos;
        return true;
    }

    private boolean send(String text, long nowNanos) {
        String msg = ChatText.clean(text, MAX_SEND);
        if (msg.isEmpty() || ChatText.looksLikeCommand(msg) || output == null) {
            return false;
        }
        if (sentOnce && nowNanos - lastSent < MIN_INTERVAL_NANOS) {
            return false;
        }
        if (!output.test(msg)) {
            return false;
        }
        sentOnce = true;
        lastSent = nowNanos;
        return true;
    }
}
