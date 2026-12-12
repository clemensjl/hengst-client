package io.github.clemensjl.hengst.mod.common.platform;

import java.util.Collections;
import java.util.List;

/** Read-only view of the game state. Call from the client thread only. */
public interface GameView {
    boolean inWorld();

    double playerX();

    double playerY();

    double playerZ();

    float playerYaw();

    /**
     * The player's pitch in degrees (-90 looking up to 90 looking down), 0 without a player. Read when freelook starts;
     * must not allocate. The default is 0.
     */
    default float playerPitch() {
        return 0f;
    }

    /** F1. */
    boolean hudHidden();

    /** F3. */
    boolean debugOverlayOpen();

    /** Any screen is open (chat, inventory, menu). */
    boolean screenOpen();

    /** Null in single player or the main menu. */
    String serverAddress();

    /**
     * The host the client actually connected to for the current {@link #serverAddress()}, as the game resolved it
     * (IDN), without port. It differs from the typed address after a server transfer (1.20.5 and later: the game
     * connects to a new host but keeps the server entry). Null when unknown, in single player and without a server;
     * 1.8.9 has no transfers and answers null. Server locks apply if either this or the typed address is listed.
     */
    default String serverTarget() {
        return null;
    }

    /**
     * The own player's latency as reported by the server, in milliseconds; -1 in single player, without a connection
     * or without the own entry in the player list. Allocation free.
     */
    int pingMillis();

    /**
     * The client's world instance, compared by reference only; null without a world. A new instance on joining a world
     * and on a dimension change. Allocation free. Consumers compare it with the value they stored and replace that
     * value every tick; they must not keep it beyond the world's life (it references the world object).
     */
    Object worldIdentity();

    /**
     * The server (or the client's own option) asks for reduced debug info: vanilla's debug screen then hides the
     * position and the facing. Modules that show what vanilla withholds there (coordinates, direction, speed) show
     * nothing while it is set. False outside a world. Allocation free.
     */
    boolean reducedDebugInfo();

    /**
     * The JVM's used heap in bytes (total minus free). The default asks {@link Runtime}, which does not allocate; no
     * adapter work. The F3 screen shows the same figure.
     */
    default long memoryUsedBytes() {
        Runtime r = Runtime.getRuntime();
        return r.totalMemory() - r.freeMemory();
    }

    /** The JVM's maximum heap in bytes; {@link Long#MAX_VALUE} without a limit. Does not allocate. */
    default long memoryMaxBytes() {
        return Runtime.getRuntime().maxMemory();
    }

    /**
     * A counter that the adapter raises at the end of every resource reload (pack selection changed, F3+T, language
     * change). Read per tick; must not allocate. The default stays 0 (no reload is ever reported).
     */
    default long resourcePackGeneration() {
        return 0;
    }

    /**
     * The names of the active resource packs as the game shows them, topmost first, without the game's own default
     * pack. May allocate: call only after {@link #resourcePackGeneration()} changed.
     */
    default List<String> resourcePackNames() {
        return Collections.emptyList();
    }

    /**
     * The player's food saturation as the server sent it (0 to 20). Read per tick; must not allocate. The default is 0.
     */
    default float saturation() {
        return 0f;
    }

    /**
     * The player's food level (0 to 20), or -1 where the game draws no hunger bar: no player, creative, spectator.
     * Read per tick and per frame; must not allocate. The default is -1.
     */
    default int foodLevel() {
        return -1;
    }

    /**
     * The health of a ridden animal replaces the hunger bar this frame (the game then draws no hunger bar). Read per
     * frame; must not allocate. The default is false.
     */
    default boolean vehicleHealthShown() {
        return false;
    }

    /**
     * The player's hurt animation ticks (the game sets 10 when the player takes damage and counts down to 0 each tick);
     * 0 without a player. Read per tick; must not allocate. The default is 0.
     */
    default int playerHurtTime() {
        return 0;
    }

    // ---- M8 ----

    /**
     * The id of the current dimension ("minecraft:overworld"; 1.8.9 its name), or null. May allocate: the core asks
     * only when the world changed. Foreign text: compared, never used in a file name.
     */
    default String dimensionId() {
        return null;
    }

    /**
     * The save folder name of the single player world being played, or null on a server. May allocate: asked only when
     * the world changed. Foreign text: only ever hashed into a file name.
     */
    default String singleplayerWorld() {
        return null;
    }

    /** True when the adapter cannot say where this frame's camera is (the camera methods would be wrong). */
    default boolean cameraDetached() {
        return false;
    }

    /** The camera position for this frame; the default is the player's eyes. Must not allocate. */
    default double cameraX() {
        return playerX();
    }

    default double cameraY() {
        return playerY() + 1.62;
    }

    default double cameraZ() {
        return playerZ();
    }

    /** The camera's yaw and pitch in degrees for this frame; the default is the player's. */
    default float cameraYaw() {
        return playerYaw();
    }

    default float cameraPitch() {
        return playerPitch();
    }

    /** The vertical field of view of this frame in degrees. The default is 70. */
    default float fovDegrees() {
        return 70f;
    }
}
