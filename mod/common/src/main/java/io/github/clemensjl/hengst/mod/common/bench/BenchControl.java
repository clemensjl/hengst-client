package io.github.clemensjl.hengst.mod.common.bench;

import java.util.List;

/**
 * What the measuring mode needs from one game version. An adapter creates its implementation only when
 * {@link BenchRun#ACTIVE} is true. All methods run on the client thread, from the client tick; none is called per frame.
 */
public interface BenchControl {
    /** The title screen is shown and the game has finished loading its resources. */
    boolean titleScreenShown();

    /**
     * Opens the single player world with this folder name, or creates it (default world type, this seed, creative,
     * commands allowed) if there is none. Called once, from the title screen; the world loads in the following ticks.
     */
    void openOrCreateWorld(String name, long seed);

    /**
     * The server commands (without slash) that fix the scene on this version: peaceful, noon, clear weather, day and
     * weather cycles off, no mob spawning. Run once in order when the world is entered.
     */
    List<String> setupCommands();

    /** Sends one command as the player (the world allows commands). */
    void runServerCommand(String command);

    /** Sets the player's view, in degrees (yaw 0 = south, as the game counts it; not wrapped, may exceed 360). */
    void setView(float yaw, float pitch);

    /** The game window has the input focus. Must not allocate. */
    boolean windowFocused();

    /** The local player exists and is alive. Must not allocate. */
    boolean playerAlive();

    /** The graphics renderer's name as the driver reports it. */
    String glRenderer();

    /** Number of loaded top-level mods (the game, Java and the loader itself not counted). */
    int loadedModCount();

    /** Closes the game the way its quit button does (the world is saved and left). */
    void stopGame();
}
