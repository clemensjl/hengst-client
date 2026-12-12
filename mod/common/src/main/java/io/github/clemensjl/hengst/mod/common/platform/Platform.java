package io.github.clemensjl.hengst.mod.common.platform;

import java.nio.file.Path;

public interface Platform {
    GameVersion version();

    /** A long-lived object; must not allocate per call. */
    GameView game();

    /** A long-lived object; must not allocate per call. */
    InputView input();

    /**
     * The player's equipment and effects. A long-lived object; must not allocate per call. The default has nothing
     * (adapters override it from M1b on).
     */
    default ItemView items() {
        return ItemView.NONE;
    }

    /** The config folder inside the game directory. */
    Path configDir();

    /**
     * Current game language, for example "de_de" (1.8.9 reports "de_DE"); null while the game has not loaded its
     * language yet (the core treats that as not read and reads again in the tick). Throw only on a real failure.
     */
    String languageCode();

    void logWarning(String message);

    /**
     * Replaces the current screen. Takes effect synchronously: when this returns, the screen is current (the core's
     * tick fallback relies on that).
     */
    void openScreen(UiScreen screen);

    /**
     * Closes only the mod's own screen, and only if that screen is still the current one; otherwise does nothing.
     * The adapter marks its host screen as removed BEFORE it forwards {@code closed()} to the {@link UiScreen}, so
     * this does nothing for a host that is removed or no longer current and never calls the game's set-screen
     * re-entrantly.
     */
    void closeScreen();

    /**
     * M6: sends one chat message as the player (never a command: the core refuses texts that start with a slash, the
     * adapter uses the game's chat path, not its command path). Client thread. True if the game took it; false without
     * a connection. The default sends nothing.
     */
    default boolean sendChat(String message) {
        return false;
    }

    /** M8: the loaded top surface of the current world (minimap). A long-lived object. The default has no world. */
    default MapView map() {
        return MapView.NONE;
    }

    /** M8: a new texture of the given size, or null if the version cannot make one. Client (render) thread. */
    default DynamicImage createImage(int width, int height) {
        return null;
    }

    /** M8: the game's screenshot folder of this instance, or null. Only read, never written by the mod. */
    default Path screenshotsDir() {
        return null;
    }
}
