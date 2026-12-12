package io.github.clemensjl.hengst.mod.common.ui;

import io.github.clemensjl.hengst.mod.common.I18n;
import io.github.clemensjl.hengst.mod.common.chat.ChatText;
import io.github.clemensjl.hengst.mod.common.config.ModuleConfig;
import io.github.clemensjl.hengst.mod.common.config.ProfileStore;
import io.github.clemensjl.hengst.mod.common.feature.Feature;
import io.github.clemensjl.hengst.mod.common.feature.FeatureGroup;
import io.github.clemensjl.hengst.mod.common.feature.OptionSpec;
import io.github.clemensjl.hengst.mod.common.feature.VanillaTweak;
import io.github.clemensjl.hengst.mod.common.feature.tweaks.CrosshairTweak;
import io.github.clemensjl.hengst.mod.common.hud.CrosshairModel;
import io.github.clemensjl.hengst.mod.common.hud.HudModule;
import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.UiKey;
import io.github.clemensjl.hengst.mod.common.platform.UiScreen;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.function.BooleanSupplier;
import java.util.function.Consumer;
import java.util.function.DoubleConsumer;
import java.util.function.DoubleSupplier;
import java.util.function.Supplier;

/**
 * The settings screen: feature list with switches on the left, the options of the selected feature on the right,
 * profile controls on top. Drawn by common; the adapters only forward input. It does not close itself:
 * {@code onClose} (see {@link ScreenClose}) saves, rebuilds the renderer and closes the game screen.
 * Labels, layout and fitted texts are built on open, on profile or option changes and on resize, not per frame.
 */
public final class SettingsScreen implements UiScreen {
    private static final int MARGIN = 8;
    private static final int ROW = 20;
    private static final int GAP = 4;
    private static final int HEADER_Y = 8;
    private static final int HEADER_H = 20;
    private static final int LIST_Y = 36;
    private static final int DONE_H = 20;
    private static final int TOGGLE_W = 20;
    private static final int DIM = 0xC0101010;
    private static final int WARNING = 0xFFFF5555;
    private static final int NOTICE = 0xFFAAAAAA;
    private static final int GROUP_TEXT = 0xFFAAAAAA;
    private static final String[] NO_LINES = new String[0];
    // Crosshair preview box: tall enough for the largest crosshair (21 px each way from the centre) on a sky-like blue.
    private static final int PREVIEW_H = 44;
    private static final int PREVIEW_BG = 0xFF5B7FA6;

    private static final String[] COLOR_KEYS = {"white", "yellow", "lime", "aqua", "red", "orange", "gray", "black"};
    private static final int[] COLORS = {
        0xFFFFFFFF, 0xFFFFFF55, 0xFF55FF55, 0xFF55FFFF, 0xFFFF5555, 0xFFFFAA00, 0xFFAAAAAA, 0xFF000000
    };

    private final SettingsModel model;
    private final I18n i18n;
    private final Runnable onClose;
    private final String notice;
    private final String[] colorNames = new String[COLORS.length];
    private final ScrollList featureList = new ScrollList(0, 0, 0, 0);
    private final ScrollList optionList = new ScrollList(0, 0, 0, 0);
    private final List<Widget> header = new ArrayList<Widget>();
    private final ButtonWidget done;
    private final String deleteLabel;
    private final String confirmLabel;
    private final Set<String> unsupportedWarned = new HashSet<String>();
    private ButtonWidget deleteButton;
    // M6: the search field (bottom left, beside Done), its query, and the text fields of the selected feature's options.
    private static final int MAX_SEARCH = 32;
    private final TextFieldWidget search;
    private String query = "";
    private final List<TextFieldWidget> optionFields = new ArrayList<TextFieldWidget>();
    private boolean confirmDelete;
    private boolean closed;

    private int sw;
    private int sh;
    // Wrapped texts and their positions: rebuilt when the width changes or the failure sentence changes.
    private String shownFailure;
    private String[] noticeLines = NO_LINES;
    private String[] warnLines = NO_LINES;
    private int lineHeight;
    private int noticeY;
    private int warnY;
    // The selected feature's hint above its options: wrapped to the option panel, rebuilt on selection and layout.
    private String[] hintLines = NO_LINES;
    private boolean hintDirty = true;
    // The crosshair preview: top of its box, -1 while the selected feature is not the crosshair.
    private final CrosshairModel preview = new CrosshairModel();
    private int previewY = -1;
    private int optX;
    private int optW;
    private int listH;

    public SettingsScreen(SettingsModel model, I18n i18n, Runnable onClose) {
        this.model = model;
        this.i18n = i18n;
        this.onClose = onClose;
        this.notice = i18n.get("hengst.notice");
        for (int i = 0; i < COLORS.length; i++) {
            colorNames[i] = i18n.get("hengst.color." + COLOR_KEYS[i]);
        }
        this.deleteLabel = i18n.get("hengst.button.delete_profile");
        this.confirmLabel = i18n.get("hengst.button.confirm_delete");
        this.done = new ButtonWidget(i18n.get("hengst.button.done"), new Runnable() {
            @Override
            public void run() {
                close();
            }
        });
        // M6: the search below the feature list filters it by the shown name (a literal, case-insensitive contains).
        this.search = new TextFieldWidget("", i18n.get("hengst.search"), MAX_SEARCH, "", new Consumer<String>() {
            @Override
            public void accept(String s) {
                query = s.trim().toLowerCase(Locale.ROOT);
                buildFeatureRows();
            }
        });
        buildFeatureRows();
        refresh();
        model.warnLoadProblems();
    }

    /** The feature list under the current search query; a group heading only above a group with a match. */
    private void buildFeatureRows() {
        List<Widget> rows = new ArrayList<Widget>();
        for (FeatureGroup group : FeatureGroup.values()) {
            boolean headed = false;
            for (Feature f : model.features()) {
                if (f.group() != group || !matchesSearch(f)) {
                    continue;
                }
                if (!headed) {
                    rows.add(new GroupRow(i18n.get("hengst.group." + group.name().toLowerCase(Locale.ROOT))));
                    headed = true;
                }
                rows.add(new FeatureRow(f));
            }
        }
        featureList.setWidgets(rows, ROW);
        featureList.reset();
    }

    private boolean matchesSearch(Feature f) {
        return query.isEmpty() || ChatText.containsIgnoreCase(i18n.get("hengst.feature." + f.id()), query)
                || ChatText.containsIgnoreCase(f.id(), query);
    }

    /** Rebuilds everything that depends on the active profile. */
    private void refresh() {
        buildHeader();
        buildOptions();
        if (sw > 0) {
            positionHeader();
        }
    }

    private void buildHeader() {
        header.clear();
        confirmDelete = false;
        List<String> names = model.profiles();
        header.add(new ChoiceWidget(i18n.get("hengst.profile"), names.toArray(new String[0]),
                new Supplier<String>() {
                    @Override
                    public String get() {
                        return model.activeProfileName();
                    }
                },
                new Consumer<String>() {
                    @Override
                    public void accept(String name) {
                        model.switchTo(name);
                        refresh();
                    }
                }));
        header.add(new ButtonWidget(i18n.get("hengst.button.new_profile"), new Runnable() {
            @Override
            public void run() {
                model.copyActive();
                refresh();
            }
        }));
        deleteButton = new ButtonWidget(deleteLabel, new Runnable() {
            @Override
            public void run() {
                onDeleteClicked();
            }
        });
        header.add(deleteButton);
        header.add(new ButtonWidget(i18n.get("hengst.button.edit_hud"), new Runnable() {
            @Override
            public void run() {
                // The editor replaces this screen; the adapter's closed() for it must not close the editor.
                closed = true;
                try {
                    model.openHudEditor();
                } catch (RuntimeException e) {
                    closed = false;
                    model.fail(SettingsModel.KEY_EDITOR_FAILED, "Could not open the HUD editor: " + e);
                }
            }
        }));
    }

    /** First click asks, the second click deletes; any other click or key cancels. */
    private void onDeleteClicked() {
        if (confirmDelete) {
            confirmDelete = false;
            model.deleteActive();
            refresh();
        } else if (!ProfileStore.sameName(ProfileStore.DEFAULT, model.activeProfileName())
                && model.profiles().size() > 1) {
            confirmDelete = true;
            deleteButton.setLabel(confirmLabel);
        }
    }

    private void cancelConfirm() {
        confirmDelete = false;
        deleteButton.setLabel(deleteLabel);
    }

    private void buildOptions() {
        hintDirty = true;
        optionFields.clear();
        List<Widget> out = new ArrayList<Widget>();
        final Feature f = model.selected();
        if (f != null && model.canLockHere(f)) {
            // The player's own off switch for this server (spec 9.2): only stricter, stored in settings.json.
            out.add(new ToggleWidget(i18n.get("hengst.lock.own"), new BooleanSupplier() {
                @Override
                public boolean getAsBoolean() {
                    return model.ownLocked(f);
                }
            }, new Consumer<Boolean>() {
                @Override
                public void accept(Boolean b) {
                    model.setOwnLocked(f, b);
                    hintDirty = true;
                }
            }));
        }
        if (f != null) {
            final String id = f.id();
            // Background, shadow and colour style the HUD text; a feature that is not a HUD module has no use for them,
            // and neither has a tweak of an element the game draws itself.
            if ((f.group() == FeatureGroup.HUD || f instanceof HudModule) && !(f instanceof VanillaTweak)) {
                out.add(new ToggleWidget(i18n.get("hengst.option.background"), new BooleanSupplier() {
                    @Override
                    public boolean getAsBoolean() {
                        return model.config(id).background();
                    }
                }, new Consumer<Boolean>() {
                    @Override
                    public void accept(Boolean b) {
                        model.config(id).setBackground(b);
                        model.markChanged();
                    }
                }));
                out.add(new ToggleWidget(i18n.get("hengst.option.shadow"), new BooleanSupplier() {
                    @Override
                    public boolean getAsBoolean() {
                        return model.config(id).shadow();
                    }
                }, new Consumer<Boolean>() {
                    @Override
                    public void accept(Boolean b) {
                        model.config(id).setShadow(b);
                        model.markChanged();
                    }
                }));
                out.add(colorChoice(id));
            }
            for (OptionSpec spec : model.options(f)) {
                Widget w = optionWidget(id, spec);
                if (w != null) {
                    out.add(w);
                }
            }
        }
        optionList.setWidgets(out, ROW);
    }

    private Widget colorChoice(final String id) {
        return new ChoiceWidget(i18n.get("hengst.option.text_color"), colorNames,
                new Supplier<String>() {
                    @Override
                    public String get() {
                        int argb = model.config(id).textColor();
                        for (int i = 0; i < COLORS.length; i++) {
                            if (COLORS[i] == argb) {
                                return colorNames[i];
                            }
                        }
                        // A colour outside the table shows the first entry; the stored value is not changed.
                        return colorNames[0];
                    }
                },
                new Consumer<String>() {
                    @Override
                    public void accept(String name) {
                        for (int i = 0; i < COLORS.length; i++) {
                            if (colorNames[i].equals(name)) {
                                model.config(id).setTextColor(COLORS[i]);
                                model.markChanged();
                                return;
                            }
                        }
                    }
                });
    }

    private Widget optionWidget(final String id, final OptionSpec spec) {
        String label = i18n.first("hengst.option." + id + "." + spec.key(), "hengst.option." + spec.key());
        switch (spec.kind()) {
            case TOGGLE:
                return new ToggleWidget(label, new BooleanSupplier() {
                    @Override
                    public boolean getAsBoolean() {
                        return (Boolean) model.config(id).option(spec);
                    }
                }, new Consumer<Boolean>() {
                    @Override
                    public void accept(Boolean b) {
                        model.config(id).setOption(spec.key(), spec.coerce(b));
                        model.markChanged();
                    }
                });
            case CHOICE: {
                // The values are shown through the language files; the stored value stays the raw one.
                final String[] raw = spec.values();
                final String[] shown = new String[raw.length];
                for (int i = 0; i < raw.length; i++) {
                    shown[i] = i18n.first("hengst.choice." + id + "." + raw[i], "hengst.choice." + raw[i], raw[i]);
                }
                return new ChoiceWidget(label, shown, new Supplier<String>() {
                    @Override
                    public String get() {
                        String value = (String) model.config(id).option(spec);
                        for (int i = 0; i < raw.length; i++) {
                            if (raw[i].equals(value)) {
                                return shown[i];
                            }
                        }
                        return value;
                    }
                }, new Consumer<String>() {
                    @Override
                    public void accept(String s) {
                        for (int i = 0; i < raw.length; i++) {
                            if (shown[i].equals(s)) {
                                model.config(id).setOption(spec.key(), spec.coerce(raw[i]));
                                model.markChanged();
                                return;
                            }
                        }
                    }
                });
            }
            case INT_RANGE:
            case FLOAT_RANGE:
                // The slider reads a cached value: option() boxes a number on every call.
                final double[] cache = {((Number) model.config(id).option(spec)).doubleValue()};
                return new SliderWidget(label, spec.min(), spec.max(), spec.step(),
                        new DoubleSupplier() {
                            @Override
                            public double getAsDouble() {
                                return cache[0];
                            }
                        },
                        new DoubleConsumer() {
                            @Override
                            public void accept(double v) {
                                ModuleConfig cfg = model.config(id);
                                Object stored = spec.coerce(v);
                                cfg.setOption(spec.key(), stored);
                                cache[0] = ((Number) stored).doubleValue();
                                model.markChanged();
                            }
                        });
            case TEXT: {
                // The field keeps what is typed; the store gets it cleaned (no codes, trimmed, bounded) on every change.
                TextFieldWidget field = new TextFieldWidget(label, "", spec.maxLength(),
                        (String) model.config(id).option(spec), new Consumer<String>() {
                            @Override
                            public void accept(String s) {
                                model.config(id).setOption(spec.key(), spec.coerce(s));
                                model.markChanged();
                            }
                        });
                optionFields.add(field);
                return field;
            }
            default:
                if (unsupportedWarned.add(spec.kind().name())) {
                    model.log("Settings screen: option kind " + spec.kind() + " of " + id + "." + spec.key() + " is not supported");
                }
                return null;
        }
    }
    private void layout(Canvas c) {
        sw = c.width();
        sh = c.height();
        int leftW = sw * 40 / 100;
        int textW = sw - 2 * MARGIN;
        lineHeight = c.fontHeight() + 1;
        shownFailure = model.failureKey();
        noticeLines = TextFit.wrap(c, notice, textW);
        warnLines = shownFailure == null ? NO_LINES : TextFit.wrap(c, i18n.get(shownFailure), textW);
        done.w = Math.min(100, sw - 2 * MARGIN);
        done.h = DONE_H;
        done.x = sw - MARGIN - done.w;
        done.y = sh - MARGIN - DONE_H;
        search.x = MARGIN;
        search.y = done.y;
        search.w = Math.max(0, Math.min(160, done.x - GAP - MARGIN));
        search.h = DONE_H;
        // Bottom up: Done button, the failure sentence above it, the legal notice above that, then the lists.
        warnY = done.y - 2 - warnLines.length * lineHeight;
        noticeY = warnY - noticeLines.length * lineHeight;
        listH = Math.max(ROW, noticeY - GAP - LIST_Y);
        featureList.setBounds(MARGIN, LIST_Y, leftW, listH);
        int rightX = MARGIN + leftW + MARGIN;
        optX = rightX;
        optW = sw - MARGIN - rightX;
        positionHeader();
        layoutHint(c);
    }

    /** Wraps the selected feature's hint and moves the option list down by its height. */
    private void layoutHint(Canvas c) {
        hintDirty = false;
        Feature f = model.selected();
        String key = f == null ? null : f.hintKey();
        String lockHost = f == null ? null : model.lockReason(f);
        hintLines = key == null ? NO_LINES : TextFit.wrap(c, i18n.get(key), optW);
        if (lockHost != null) {
            // The reason on lines of its own above the hint; the host is inserted by replace, never as a format string.
            // A long host (up to 253 characters) is shortened in the middle to the panel width, for the display only.
            String shownHost = TextFit.middle(c, lockHost, optW);
            String[] reason = TextFit.wrap(c, i18n.get("hengst.lock.reason", shownHost), optW);
            String[] both = new String[reason.length + hintLines.length];
            System.arraycopy(reason, 0, both, 0, reason.length);
            System.arraycopy(hintLines, 0, both, reason.length, hintLines.length);
            hintLines = both;
        }
        int hintH = hintLines.length == 0 ? 0 : hintLines.length * lineHeight + GAP;
        // The crosshair shows a preview of its options between the hint and the option rows.
        boolean preview = f instanceof CrosshairTweak;
        previewY = preview ? LIST_Y + hintH : -1;
        int previewH = preview ? PREVIEW_H + GAP : 0;
        int h = Math.max(ROW, listH - hintH - previewH);
        optionList.setBounds(optX, LIST_Y + hintH + previewH, optW, h);
    }

    private void positionHeader() {
        int pw = Math.max(60, sw * 25 / 100);
        Widget choice = header.get(0);
        choice.x = MARGIN;
        choice.y = HEADER_Y;
        choice.w = pw;
        choice.h = HEADER_H;
        int start = MARGIN + pw + GAP;
        int n = header.size() - 1;
        int bw = (sw - MARGIN - start - (n - 1) * GAP) / n;
        for (int i = 1; i < header.size(); i++) {
            Widget b = header.get(i);
            b.x = start + (i - 1) * (bw + GAP);
            b.y = HEADER_Y;
            b.w = bw;
            b.h = HEADER_H;
        }
    }

    @Override
    public void render(Canvas c, int mx, int my, float partialTick) {
        if (c.width() != sw || c.height() != sh || model.failureKey() != shownFailure) {
            layout(c);
        } else if (hintDirty) {
            layoutHint(c);
        }
        c.fill(0, 0, sw, sh, DIM);
        for (int i = 0; i < header.size(); i++) {
            header.get(i).render(c, mx, my);
        }
        featureList.render(c, mx, my);
        optionList.render(c, mx, my);
        for (int k = 0; k < hintLines.length; k++) {
            c.text(hintLines[k], optX, LIST_Y + k * lineHeight, NOTICE, true);
        }
        Feature selected = model.selected();
        if (previewY >= 0 && selected != null) {
            c.fill(optX, previewY, optX + optW, previewY + PREVIEW_H, PREVIEW_BG);
            // rebuilds only when an option changed since the last frame
            CrosshairTweak.configure(preview, model.config(selected.id()));
            preview.draw(c, optX + optW / 2, previewY + PREVIEW_H / 2);
        }
        for (int k = 0; k < noticeLines.length; k++) {
            c.text(noticeLines[k], MARGIN, noticeY + k * lineHeight, NOTICE, true);
        }
        for (int k = 0; k < warnLines.length; k++) {
            c.text(warnLines[k], MARGIN, warnY + k * lineHeight, WARNING, true);
        }
        done.render(c, mx, my);
        search.render(c, mx, my);
    }

    @Override
    public boolean mouseClicked(int mx, int my, int button) {
        if (confirmDelete && !deleteButton.inside(mx, my)) {
            cancelConfirm();
        }
        // One focused text field at most: a click takes the focus from every field it is not inside.
        for (int i = 0; i < optionFields.size(); i++) {
            optionFields.get(i).setFocused(false);
        }
        if (search.mouseClicked(mx, my, button)) {
            return true;
        }
        for (int i = 0; i < header.size(); i++) {
            if (header.get(i).mouseClicked(mx, my, button)) {
                return true;
            }
        }
        return featureList.mouseClicked(mx, my, button)
                || optionList.mouseClicked(mx, my, button)
                || done.mouseClicked(mx, my, button);
    }

    @Override
    public boolean mouseReleased(int mx, int my, int button) {
        featureList.mouseReleased();
        optionList.mouseReleased();
        return true;
    }

    @Override
    public boolean mouseDragged(int mx, int my, int button) {
        return featureList.mouseDragged(mx, my) || optionList.mouseDragged(mx, my);
    }

    @Override
    public boolean mouseScrolled(int mx, int my, double amount) {
        if (featureList.contains(mx, my)) {
            featureList.scroll(amount);
            return true;
        }
        if (optionList.contains(mx, my)) {
            optionList.scroll(amount);
            return true;
        }
        return false;
    }

    @Override
    public boolean keyPressed(UiKey key, boolean shift, boolean control) {
        if (confirmDelete) {
            cancelConfirm();
        }
        TextFieldWidget field = focusedField();
        if (field != null) {
            // Escape first leaves the field; the next one closes the screen.
            if (key == UiKey.ESCAPE) {
                field.setFocused(false);
                return true;
            }
            if (field.keyPressed(key)) {
                return true;
            }
        }
        if (key == UiKey.ESCAPE) {
            close();
            return true;
        }
        return false;
    }

    @Override
    public boolean charTyped(char c) {
        TextFieldWidget field = focusedField();
        return field != null && field.charTyped(c);
    }

    private TextFieldWidget focusedField() {
        if (search.focused()) {
            return search;
        }
        for (int i = 0; i < optionFields.size(); i++) {
            if (optionFields.get(i).focused()) {
                return optionFields.get(i);
            }
        }
        return null;
    }

    @Override
    public void closed() {
        close();
    }

    private void close() {
        if (!closed) {
            closed = true;
            onClose.run();
        }
    }

    // Package-private for tests.
    List<Widget> headerWidgets() {
        return header;
    }

    ScrollList featureList() {
        return featureList;
    }

    ScrollList optionList() {
        return optionList;
    }

    Widget doneButton() {
        return done;
    }

    TextFieldWidget searchField() {
        return search;
    }

    /** A group heading in the feature list: text only, no fill, not clickable. */
    private static final class GroupRow extends Widget {
        private final String name;

        GroupRow(String name) {
            this.name = name;
        }

        @Override
        public void render(Canvas c, int mx, int my) {
            c.text(fitted(c, name, w - 6), x + 4, y + (h - c.fontHeight()) / 2, GROUP_TEXT, true);
        }

        @Override
        public String toString() {
            return "group " + name;
        }
    }

    /** One list row: the switch on the left 20 px, the rest selects the feature. */
    private final class FeatureRow extends Widget {
        private final Feature feature;
        private final String name;
        private final ToggleWidget toggle;

        FeatureRow(final Feature feature) {
            this.feature = feature;
            this.name = i18n.get("hengst.feature." + feature.id());
            final String id = feature.id();
            this.toggle = new ToggleWidget("", new BooleanSupplier() {
                @Override
                public boolean getAsBoolean() {
                    return model.config(id).enabled();
                }
            }, new Consumer<Boolean>() {
                @Override
                public void accept(Boolean b) {
                    model.config(id).setEnabled(b);
                    model.markChanged();
                }
            });
        }

        @Override
        public void render(Canvas c, int mx, int my) {
            boolean selected = model.selected() == feature;
            c.fill(x, y, x + w, y + h, selected ? 0xFF4A4A70 : inside(mx, my) ? BG_HOVER : BG);
            toggle.x = x;
            toggle.y = y;
            toggle.w = TOGGLE_W;
            toggle.h = h;
            toggle.render(c, mx, my);
            String s = fitted(c, name, w - TOGGLE_W - 6);
            // A feature a server lock switches off is greyed; the reason stands above its options.
            int colour = model.lockReason(feature) != null ? NOTICE : TEXT;
            c.text(s, x + TOGGLE_W + 4, y + (h - c.fontHeight()) / 2, colour, true);
        }

        @Override
        public boolean mouseClicked(int mx, int my, int button) {
            if (button != 0 || !inside(mx, my)) {
                return false;
            }
            toggle.x = x;
            toggle.y = y;
            toggle.w = TOGGLE_W;
            toggle.h = h;
            if (toggle.mouseClicked(mx, my, button)) {
                return true;
            }
            model.select(feature.id());
            buildOptions();
            optionList.reset();
            return true;
        }

        @Override
        public String toString() {
            return "feature " + feature.id();
        }
    }
}
