package io.github.clemensjl.hengst.mod.common.ui;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import io.github.clemensjl.hengst.mod.common.I18n;
import io.github.clemensjl.hengst.mod.common.config.Profile;
import io.github.clemensjl.hengst.mod.common.config.ProfileStore;
import io.github.clemensjl.hengst.mod.common.config.Settings;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.FeatureRegistry;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.hud.modules.CoordinatesModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.CpsModule;
import io.github.clemensjl.hengst.mod.common.hud.modules.FpsModule;
import io.github.clemensjl.hengst.mod.common.platform.GameVersion;
import io.github.clemensjl.hengst.mod.common.platform.UiKey;
import io.github.clemensjl.hengst.mod.common.platform.UiScreen;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.TestFeature;
import java.nio.file.Path;
import java.time.Clock;
import java.time.Instant;
import java.time.ZoneOffset;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.EnumSet;
import java.util.List;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** M6-1: the text field, the TEXT option kind and the search in the settings. */
class TextInputTest {
    @TempDir Path dir;
    final FakeCanvas canvas = new FakeCanvas();
    final List<String> stored = new ArrayList<String>();

    TextFieldWidget field(int max) {
        TextFieldWidget f = new TextFieldWidget("", "", max, "", stored::add);
        f.x = 0;
        f.y = 0;
        f.w = 100;
        f.h = 20;
        return f;
    }

    void type(TextFieldWidget f, String s) {
        for (char c : s.toCharArray()) f.charTyped(c);
    }

    // ---- the widget ----

    @Test void typing_needs_focus_and_a_click_inside_gives_it() {
        TextFieldWidget f = field(10);
        assertFalse(f.charTyped('a'));
        assertTrue(f.mouseClicked(5, 5, 0));
        assertTrue(f.focused());
        type(f, "abc");
        assertEquals("abc", f.value());
        assertEquals("abc", stored.get(stored.size() - 1));
        assertFalse(f.mouseClicked(500, 500, 0));
        assertFalse(f.focused(), "a click elsewhere takes the focus");
    }

    @Test void control_characters_and_formatting_codes_are_refused() {
        TextFieldWidget f = field(50);
        f.setFocused(true);
        for (char c : new char[] {'\u0000', '\n', '\r', '\t', '\u001b', '\u007f', '\u0085', '§', '\ud83d'}) {
            assertFalse(f.charTyped(c), Integer.toHexString(c));
        }
        assertEquals("", f.value());
        assertTrue(stored.isEmpty());
    }

    @Test void the_length_is_bounded() {
        TextFieldWidget f = field(5);
        f.setFocused(true);
        type(f, "abcdefgh");
        assertEquals("abcde", f.value());
    }

    @Test void editing_keys_move_and_delete() {
        TextFieldWidget f = field(20);
        f.setFocused(true);
        type(f, "hello");
        assertTrue(f.keyPressed(UiKey.LEFT));
        assertTrue(f.keyPressed(UiKey.LEFT));
        assertTrue(f.keyPressed(UiKey.BACKSPACE)); // "hel|lo" -> "he|lo"
        assertEquals("helo", f.value());
        assertTrue(f.keyPressed(UiKey.DELETE)); // "he|lo" -> "he|o"
        assertEquals("heo", f.value());
        assertTrue(f.keyPressed(UiKey.HOME));
        f.charTyped('X');
        assertEquals("Xheo", f.value());
        assertTrue(f.keyPressed(UiKey.END));
        f.charTyped('!');
        assertEquals("Xheo!", f.value());
        f.keyPressed(UiKey.HOME);
        assertTrue(f.keyPressed(UiKey.BACKSPACE), "handled, nothing to delete");
        assertEquals("Xheo!", f.value());
        f.keyPressed(UiKey.END);
        assertTrue(f.keyPressed(UiKey.DELETE));
        assertEquals("Xheo!", f.value());
        for (int i = 0; i < 10; i++) f.keyPressed(UiKey.RIGHT);
        f.charTyped('?');
        assertEquals("Xheo!?", f.value());
    }

    @Test void enter_gives_up_the_focus_and_other_keys_are_not_taken() {
        TextFieldWidget f = field(20);
        f.setFocused(true);
        assertFalse(f.keyPressed(UiKey.TAB));
        assertTrue(f.keyPressed(UiKey.ENTER));
        assertFalse(f.focused());
        assertFalse(f.keyPressed(UiKey.LEFT), "not focused");
    }

    @Test void rendering_shows_the_end_of_a_long_text_and_does_not_rebuild_per_frame() {
        TextFieldWidget f = field(64);
        f.setFocused(true);
        type(f, "abcdefghijklmnopqrstuvwxyz");
        f.render(canvas, 0, 0);
        String first = lastText();
        assertTrue(first.endsWith("xyz"), first);
        assertTrue(6 * first.length() <= f.w - 4, first);
        assertSame(f.shownText(), f.shownText());
        canvas.calls.clear();
        String cached = f.shownText();
        f.render(canvas, 0, 0);
        assertSame(cached, f.shownText(), "the fitted text is cached until the value or the width changes");
        assertEquals(first, lastText());
    }

    /** The text of the last "text" call of the fake canvas: "text <s> x y argb shadow". */
    String lastText() {
        for (int i = canvas.calls.size() - 1; i >= 0; i--) {
            String c = canvas.calls.get(i);
            if (c.startsWith("text ")) {
                String body = c.substring(5);
                for (int k = 0; k < 4; k++) body = body.substring(0, body.lastIndexOf(' '));
                return body;
            }
        }
        throw new AssertionError("no text drawn: " + canvas.calls);
    }

    // ---- the TEXT option kind ----

    @Test void a_text_option_is_cleaned_and_bounded_on_every_read() {
        OptionSpec s = OptionSpec.text("nick", "You", 16);
        assertEquals(OptionSpec.Kind.TEXT, s.kind());
        assertEquals(16, s.maxLength());
        assertEquals("You", s.coerce(null));
        assertEquals("You", s.coerce(17));
        assertEquals("Ghost", s.coerce("  §cGhost\n"));
        assertEquals("abcdefghijklmnop", s.coerce("abcdefghijklmnopqrstuvwxyz"));
        assertEquals("", s.coerce(""));
        assertThrows(IllegalArgumentException.class, () -> OptionSpec.text("x", "too long text", 4));
        assertThrows(IllegalArgumentException.class, () -> OptionSpec.text("x", "§c", 4));
        assertThrows(IllegalArgumentException.class, () -> OptionSpec.text("x", "", 0));
        assertThrows(IllegalArgumentException.class, () -> OptionSpec.text("x", "", 300));
    }

    // ---- the settings screen ----

    static final class TextOptionFeature extends TestFeature {
        static final OptionSpec NAME = OptionSpec.text("name", "", 8);

        TextOptionFeature() {
            super("texty", 30, FeatureGroup.COMFORT, EnumSet.allOf(GameVersion.class));
        }

        @Override
        public List<OptionSpec> options() {
            return Collections.singletonList(NAME);
        }
    }

    SettingsModel model;
    SettingsScreen screen;
    int closes;

    void open(Feature... features) {
        FeatureRegistry reg = new FeatureRegistry();
        for (Feature f : features) reg.register(f);
        List<String> warnings = new ArrayList<String>();
        ProfileStore store = new ProfileStore(dir, Clock.fixed(Instant.parse("2026-12-06T10:00:00Z"), ZoneOffset.UTC),
                warnings::add);
        Settings settings = new Settings();
        Profile[] active = {new Profile()};
        model = new SettingsModel(reg, GameVersion.V1_8_9, store, settings, () -> active[0], name -> {}, () -> {},
                () -> {}, () -> {}, warnings::add);
        screen = new SettingsScreen(model, I18n.load("en_us"), () -> closes++);
        screen.render(canvas, 0, 0, 0f);
    }

    List<String> rowNames() {
        List<String> out = new ArrayList<String>();
        for (Widget w : screen.featureList().widgets()) out.add(w.toString());
        return out;
    }

    void search(String text) {
        TextFieldWidget s = screen.searchField();
        assertTrue(screen.mouseClicked(s.x + 2, s.y + 2, 0));
        for (char c : text.toCharArray()) assertTrue(screen.charTyped(c));
    }

    @Test void the_search_field_filters_the_feature_list_by_shown_name() {
        open(new FpsModule(), new CpsModule(), new CoordinatesModule());
        assertEquals(Arrays.asList("group HUD", "feature fps", "feature cps", "feature coordinates"), rowNames());
        search("CP");
        assertEquals(Arrays.asList("group HUD", "feature cps"), rowNames());
        assertTrue(screen.keyPressed(UiKey.BACKSPACE, false, false));
        assertTrue(screen.keyPressed(UiKey.BACKSPACE, false, false));
        assertEquals(4, rowNames().size());
        search("zzz");
        assertEquals(Collections.<String>emptyList(), rowNames());
    }

    @Test void the_search_is_literal() {
        open(new FpsModule(), new CpsModule());
        search(".*");
        assertTrue(rowNames().isEmpty(), rowNames().toString());
    }

    @Test void escape_leaves_a_focused_field_first_then_closes() {
        open(new FpsModule());
        search("f");
        assertTrue(screen.keyPressed(UiKey.ESCAPE, false, false));
        assertEquals(0, closes);
        assertFalse(screen.searchField().focused());
        assertTrue(screen.keyPressed(UiKey.ESCAPE, false, false));
        assertEquals(1, closes);
    }

    @Test void typing_without_a_focused_field_does_nothing() {
        open(new FpsModule());
        assertFalse(screen.charTyped('x'));
        assertEquals("", screen.searchField().value());
    }

    @Test void a_text_option_is_edited_in_the_option_panel_and_stored_cleaned() {
        TextOptionFeature f = new TextOptionFeature();
        open(f);
        for (Widget row : screen.featureList().widgets()) {
            if (row.toString().equals("feature texty")) assertTrue(screen.mouseClicked(row.x + 30, row.y + 2, 0));
        }
        assertEquals(f, model.selected());
        screen.render(canvas, 0, 0, 0f);
        TextFieldWidget w = null;
        for (Widget x : screen.optionList().widgets()) {
            if (x instanceof TextFieldWidget) w = (TextFieldWidget) x;
        }
        assertTrue(w != null, "a text field for the TEXT option");
        screen.optionList().widgets();
        screen.mouseClicked(w.x + w.w - 2, w.y + 2, 0);
        assertTrue(w.focused());
        for (char c : " Ghost Rider".toCharArray()) screen.charTyped(c);
        assertEquals(" Ghost R", w.value(), "the field takes at most the option's length");
        assertEquals("Ghost R", model.config("texty").option(TextOptionFeature.NAME), "stored trimmed");
        assertTrue(screen.searchField() != w);
        assertFalse(screen.searchField().focused(), "one field has the focus");
    }

    @Test void a_ui_screen_ignores_typed_characters_by_default() {
        UiScreen bare = new UiScreen() {
            @Override public void render(io.github.clemensjl.hengst.mod.common.platform.Canvas c, int x, int y, float t) {}
            @Override public boolean mouseClicked(int x, int y, int b) { return false; }
            @Override public boolean mouseReleased(int x, int y, int b) { return false; }
            @Override public boolean mouseDragged(int x, int y, int b) { return false; }
            @Override public boolean mouseScrolled(int x, int y, double a) { return false; }
            @Override public boolean keyPressed(UiKey k, boolean s, boolean c) { return false; }
            @Override public void closed() {}
        };
        assertFalse(bare.charTyped('a'));
        assertEquals(UiKey.HOME, UiKey.valueOf("HOME"));
        assertEquals(UiKey.END, UiKey.valueOf("END"));
    }
}
