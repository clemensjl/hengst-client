package io.github.clemensjl.hengst.mod.common.bench;

import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.GameView;
import io.github.clemensjl.hengst.mod.common.platform.TimeSource;
import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;

/**
 * One measuring run, driven by the client tick: wait for the title screen, open or create the world, fix the scene
 * with the version's commands, turn the view a fixed angle per tick (a turntable at the spawn), warm up, record the
 * frame times, write the result, close the game. A run that starts while a world is already open uses that world.
 *
 * <p>Exists only with {@code -Dhengst.bench} (see {@link #ACTIVE}) or in the in-game tests. Client thread only.
 * {@link #onFrame} and {@link #tick} allocate nothing while warming up and measuring; the start of the measurement
 * allocates the frame array once, the end builds and writes the result.
 */
public final class BenchRun {
    /** The measuring mode is requested: the system property is set. Read once; without it no run is ever created. */
    public static final boolean ACTIVE = System.getProperty(BenchConfig.PROPERTY) != null;

    /** Title screen plus world load may take this long before the run gives up (problem {@code worldNotLoaded}). */
    static final long LOAD_TIMEOUT_NANOS = 600L * 1_000_000_000L;
    private static final double TICKS_PER_SECOND = 20.0;

    /** Phases in order; {@code DONE} after the result was written (or could not be) and the game was told to stop. */
    public enum Phase { WAIT_TITLE, OPENING, WARMUP, MEASURE, DONE }

    private final BenchConfig config;
    private final BenchControl control;
    private final GameView game;
    private final GameVersion version;
    private final TimeSource time;
    private final Consumer<String> log;
    private final FrameRecorder recorder = new FrameRecorder();
    private final double degreesPerTick;

    private Phase phase = Phase.WAIT_TITLE;
    private boolean started;
    private long startNanos;
    private long phaseNanos;
    private long turnTicks;
    private boolean screenOpened;

    public BenchRun(BenchConfig config, BenchControl control, GameView game, GameVersion version, TimeSource time,
            Consumer<String> log) {
        this.config = config;
        this.control = control;
        this.game = game;
        this.version = version;
        this.time = time;
        this.log = log;
        degreesPerTick = config.degreesPerSecond() / TICKS_PER_SECOND;
    }

    public Phase phase() {
        return phase;
    }

    /** Once per rendered frame. Records only while measuring. */
    public void onFrame() {
        recorder.onFrame(time.nanoTime());
    }

    /** Once per client tick (end of tick). */
    public void tick() {
        long now = time.nanoTime();
        if (!started) {
            started = true;
            startNanos = now;
        }
        switch (phase) {
            case WAIT_TITLE:
                if (game.inWorld()) {
                    enterWorld(now);
                } else if (control.titleScreenShown()) {
                    log.accept("Hengst bench: opening world " + config.world());
                    // First: if opening throws, the core logs it once and the load timeout ends the run (no retry
                    // every tick).
                    phase = Phase.OPENING;
                    control.openOrCreateWorld(config.world(), config.seed());
                } else {
                    checkLoadTimeout(now);
                }
                break;
            case OPENING:
                if (game.inWorld() && !game.screenOpen()) {
                    enterWorld(now);
                } else {
                    checkLoadTimeout(now);
                }
                break;
            case WARMUP:
                if (!game.inWorld()) {
                    finish("worldLeft");
                    return;
                }
                turn();
                if (now - phaseNanos >= config.warmupSeconds() * 1_000_000_000L) {
                    phaseNanos = now;
                    recorder.begin(now, control.windowFocused());
                    phase = Phase.MEASURE;
                }
                break;
            case MEASURE:
                if (!game.inWorld()) {
                    finish("worldLeft");
                    return;
                }
                if (!control.playerAlive()) {
                    finish("playerDead");
                    return;
                }
                if (game.screenOpen()) {
                    screenOpened = true;
                }
                recorder.setFocused(control.windowFocused());
                turn();
                if (now - phaseNanos >= config.measureSeconds() * 1_000_000_000L) {
                    finish(null);
                }
                break;
            default:
                break;
        }
    }

    private void checkLoadTimeout(long now) {
        if (now - startNanos >= LOAD_TIMEOUT_NANOS) {
            finish("worldNotLoaded");
        }
    }

    private void enterWorld(long now) {
        List<String> commands = control.setupCommands();
        for (int i = 0; i < commands.size(); i++) {
            control.runServerCommand(commands.get(i));
        }
        log.accept("Hengst bench: in the world, warming up for " + config.warmupSeconds() + " s");
        phase = Phase.WARMUP;
        phaseNanos = now;
        turn();
    }

    /**
     * The yaw after this tick: a fixed angle per tick from 0. Not wrapped to [0, 360): the game interpolates the
     * camera between the previous and this tick's yaw, and a jump from 359.7 to 0 would sweep the view backwards for
     * one frame (the game itself never wraps the player's yaw). Allocation free.
     */
    private void turn() {
        turnTicks++;
        control.setView((float) (degreesPerTick * turnTicks), (float) config.pitch());
    }

    /** Ends the run: statistics, result file, stop. {@code abort} is a problem that ended the run early, or null. */
    private void finish(String abort) {
        recorder.end();
        phase = Phase.DONE;
        BenchStats stats = recorder.frames() == null
                ? BenchStats.of(new long[0], 0, 0)
                : BenchStats.of(recorder.frames(), recorder.count(), recorder.focusedNanos());
        List<String> problems = new ArrayList<String>();
        if (abort != null) {
            problems.add(abort);
        }
        if (stats.frames > 0 && stats.focusShare < 1.0) {
            problems.add("unfocused");
        }
        if (screenOpened) {
            problems.add("screenOpened");
        }
        if (recorder.overflowed()) {
            problems.add("frameCapacity");
        }
        if (stats.frames == 0 && abort == null) {
            problems.add("noFrames");
        }
        try {
            BenchResult.write(config.resultFile(), BenchResult.toJson(config, stats, problems,
                    BenchResult.Environment.capture(version.id(), control)));
            log.accept("Hengst bench: result written to " + config.resultFile() + " (" + stats.frames + " frames, "
                    + (problems.isEmpty() ? "valid" : "invalid: " + problems) + ")");
        } catch (IOException | RuntimeException e) {
            log.accept("Hengst bench: writing the result to " + config.resultFile() + " failed: " + e);
        }
        control.stopGame();
    }
}
