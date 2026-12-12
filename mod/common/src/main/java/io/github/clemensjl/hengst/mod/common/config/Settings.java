package io.github.clemensjl.hengst.mod.common.config;

import java.util.LinkedHashMap;
import java.util.Map;

/** Global settings: which profile is active. */
public final class Settings {
    private String activeProfile = ProfileStore.DEFAULT;
    // keys other than "schema" and "activeProfile", kept so that a newer version's data is written back
    final Map<String, Object> extras = new LinkedHashMap<String, Object>();

    /** A value of another key of settings.json, as read (maps, lists, strings, numbers); null if absent. */
    public Object extra(String key) {
        return extras.get(key);
    }

    /** Replaces the value of another key; written with the next save. */
    public void setExtra(String key, Object value) {
        extras.put(key, value);
    }

    public String activeProfile() {
        return activeProfile;
    }

    /** @throws IllegalArgumentException if the name is not a valid profile name */
    public void setActiveProfile(String name) {
        if (!ProfileStore.isValidName(name)) {
            throw new IllegalArgumentException("invalid profile name: " + name);
        }
        this.activeProfile = name;
    }
}
