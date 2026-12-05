package io.github.clemensjl.hengst.mod.common.hud;

/**
 * The saturation as text with one decimal ("5.4"). Built in the tick and only when the shown tenth changes: one String
 * per change, nothing in the steady state. Client thread only.
 */
public final class SaturationText {
    private int tenths = -1;
    private String text;
    private int builds;

    /** Updates for the current value and returns the text; builds a new String only if the shown tenth changed. */
    public String update(float saturation) {
        int t = Math.round(Math.max(0f, saturation) * 10f);
        if (t != tenths) {
            tenths = t;
            text = (t / 10) + "." + (t % 10);
            builds++;
        }
        return text;
    }

    /** The last built text; null before the first {@link #update}. */
    public String text() {
        return text;
    }

    /** How many texts were built; for tests. */
    public int builds() {
        return builds;
    }
}
