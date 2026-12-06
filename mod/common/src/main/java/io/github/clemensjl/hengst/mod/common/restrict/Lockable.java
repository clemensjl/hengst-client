package io.github.clemensjl.hengst.mod.common.restrict;

import java.util.Arrays;
import java.util.Collections;
import java.util.LinkedHashSet;
import java.util.Set;

/**
 * The features a server lock can switch off, by id. Spec 9.1 names 13 reach, 24 freelook, 36 hitboxes, 44 waypoints and
 * 45 minimap; the owner's decision for phase 7 adds what large servers publicly ban, which covers the M3 combat and
 * movement features 12 combo, 22 cooldowns, 27 hit colour, 30 old animations and 41 toggle sprint; M6 adds 46 auto
 * text (AutoGG and auto-text keys), the only feature that sends chat messages. Every other feature
 * stays as the player set it, whatever a list or a settings entry says.
 */
public final class Lockable {
    private static final Set<String> IDS = Collections.unmodifiableSet(new LinkedHashSet<String>(Arrays.asList(
            "combo", "reach", "cooldowns", "freelook", "hit_color", "old_animations", "hitboxes", "waypoints",
            "toggle_sprint", "minimap",
            // M6: 46 AutoGG and auto-text keys send chat messages, which some servers' rules forbid.
            "auto_text")));

    private Lockable() {}

    public static boolean is(String id) {
        return id != null && IDS.contains(id);
    }

    public static Set<String> ids() {
        return IDS;
    }
}
