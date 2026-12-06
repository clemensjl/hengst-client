package io.github.clemensjl.hengst.mod.common.ui;

import io.github.clemensjl.hengst.mod.common.feature.Feature;

/** What the settings show about server locks (spec 9.2); the core answers for the server it is connected to. */
public interface LockView {
    /** Nothing locked, nothing lockable: outside a server and for tests without locks. */
    LockView NONE = new LockView() {
        @Override public String server() {
            return null;
        }

        @Override public boolean lockable(Feature f) {
            return false;
        }

        @Override public boolean listLocked(Feature f) {
            return false;
        }

        @Override public boolean ownLocked(Feature f) {
            return false;
        }

        @Override public void setOwnLocked(Feature f, boolean locked) {
            throw new IllegalStateException("not on a server");
        }
    };

    /** The normalized host of the current server, or null (single player, menu, an address that is no host). */
    String server();

    /** Whether a server lock may switch this feature off. */
    boolean lockable(Feature f);

    /** Locked by the shipped list on this server: binding. */
    boolean listLocked(Feature f);

    /** Locked by the player's own switch for this server. */
    boolean ownLocked(Feature f);

    /**
     * Sets the player's own switch for this server; it takes effect with the next configuration pass (closing the
     * settings). Stored in settings.json.
     *
     * @throws IllegalStateException outside a server
     * @throws IllegalArgumentException for a feature that is not lockable
     */
    void setOwnLocked(Feature f, boolean locked);
}
