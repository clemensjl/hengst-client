package io.github.clemensjl.hengst.mod.common.map;

import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.UiKey;
import io.github.clemensjl.hengst.mod.common.platform.UiScreen;
import io.github.clemensjl.hengst.mod.common.ui.ButtonWidget;
import io.github.clemensjl.hengst.mod.common.ui.TextFieldWidget;
import io.github.clemensjl.hengst.mod.common.ui.Widget;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Function;

/**
 * The waypoint list (feature 44): name and dimension of every point of this server or world, with hide/show, rename
 * and remove (a second click confirms). Coordinates are not listed. Names are drawn as cleaned plain text. Changes go
 * through {@link WaypointsFeature}, which saves them. Nothing is copied or sent.
 */
public final class WaypointListScreen implements UiScreen {
    private static final int ROW = 22;
    private static final int TOP = 44;
    private static final int TEXT = 0xFFFFFFFF;
    private static final int DIM = 0xFFA0A0A0;

    private final WaypointsFeature waypoints;
    private final Function<String, String> i18n;
    private final Runnable close;
    private final List<Widget> widgets = new ArrayList<Widget>();
    private final TextFieldWidget nameField;
    private int renaming = -1;
    private int confirm = -1;
    private int scroll;
    private int built = -1;
    private int width;
    private int height;

    public WaypointListScreen(WaypointsFeature waypoints, Function<String, String> i18n, Runnable close) {
        this.waypoints = waypoints;
        this.i18n = i18n;
        this.close = close;
        nameField = new TextFieldWidget(i18n.apply("hengst.waypoints.rename"), "", WaypointCodec.MAX_NAME, "", s -> { });
    }

    private void rebuild(Canvas c) {
        width = c.width();
        height = c.height();
        widgets.clear();
        List<Waypoint> pts = waypoints.points();
        int rows = Math.max(1, (height - TOP - 8) / ROW);
        scroll = Math.max(0, Math.min(scroll, pts.size() - rows));
        for (int r = 0; r < rows && scroll + r < pts.size(); r++) {
            final int i = scroll + r;
            int y = TOP + r * ROW;
            int x = width - 8;
            x = add(i18n.apply(confirm == i ? "hengst.waypoints.sure" : "hengst.waypoints.remove"), x, y, () -> {
                if (confirm == i) {
                    waypoints.remove(i);
                    confirm = -1;
                    renaming = -1;
                } else {
                    confirm = i;
                }
                built = -1;
            }, c);
            x = add(i18n.apply("hengst.waypoints.rename"), x, y, () -> {
                renaming = i;
                confirm = -1;
                nameField.setValue(waypoints.points().get(i).name());
                nameField.setFocused(true);
                built = -1;
            }, c);
            add(i18n.apply(pts.get(i).visible() ? "hengst.waypoints.hide" : "hengst.waypoints.show"), x, y, () -> {
                waypoints.setVisible(i, !waypoints.points().get(i).visible());
                confirm = -1;
                built = -1;
            }, c);
        }
        nameField.x = 8;
        nameField.y = 20;
        nameField.w = Math.min(200, width - 16);
        nameField.h = 16;
        built = pts.size();
    }

    private int add(String label, int right, int y, Runnable action, Canvas c) {
        ButtonWidget b = new ButtonWidget(label, action);
        b.w = c.textWidth(label) + 10;
        b.h = 18;
        b.x = right - b.w;
        b.y = y;
        widgets.add(b);
        return b.x - 4;
    }

    @Override
    public void render(Canvas c, int mouseX, int mouseY, float partialTick) {
        List<Waypoint> pts = waypoints.points();
        if (built != pts.size() || width != c.width() || height != c.height()) {
            rebuild(c);
        }
        c.fill(0, 0, c.width(), c.height(), 0xC0000000);
        c.text(i18n.apply("hengst.waypoints.title"), 8, 6, TEXT, true);
        if (renaming >= 0) {
            nameField.render(c, mouseX, mouseY);
        }
        if (pts.isEmpty()) {
            c.text(i18n.apply("hengst.waypoints.empty"), 8, TOP, DIM, false);
        }
        int rows = Math.max(1, (c.height() - TOP - 8) / ROW);
        for (int r = 0; r < rows && scroll + r < pts.size(); r++) {
            Waypoint p = pts.get(scroll + r);
            int y = TOP + r * ROW + 5;
            c.text(p.name(), 8, y, p.visible() ? TEXT : DIM, false);
            String dim = p.dimension();
            int colon = dim.indexOf(':');
            c.text(colon >= 0 ? dim.substring(colon + 1) : dim, 8 + c.textWidth("M") * (WaypointCodec.MAX_NAME / 2 + 2),
                    y, DIM, false);
        }
        for (int i = 0; i < widgets.size(); i++) {
            widgets.get(i).render(c, mouseX, mouseY);
        }
    }

    private void commitRename() {
        if (renaming >= 0) {
            waypoints.rename(renaming, nameField.value());
        }
        renaming = -1;
        nameField.setFocused(false);
        built = -1;
    }

    @Override
    public boolean mouseClicked(int mouseX, int mouseY, int button) {
        if (renaming >= 0 && nameField.mouseClicked(mouseX, mouseY, button)) {
            return true;
        }
        List<Widget> now = new ArrayList<Widget>(widgets);
        for (Widget w : now) {
            if (w.mouseClicked(mouseX, mouseY, button)) {
                return true;
            }
        }
        if (confirm >= 0) {
            confirm = -1;
            built = -1;
        }
        return false;
    }

    @Override
    public boolean mouseReleased(int mouseX, int mouseY, int button) {
        return false;
    }

    @Override
    public boolean mouseDragged(int mouseX, int mouseY, int button) {
        return false;
    }

    @Override
    public boolean mouseScrolled(int mouseX, int mouseY, double amount) {
        scroll = Math.max(0, scroll + (amount > 0 ? -1 : 1));
        built = -1;
        return true;
    }

    @Override
    public boolean keyPressed(UiKey key, boolean shift, boolean control) {
        if (renaming >= 0) {
            if (key == UiKey.ESCAPE) {
                renaming = -1;
                nameField.setFocused(false);
                return true;
            }
            if (key == UiKey.ENTER) {
                commitRename();
                return true;
            }
            return nameField.keyPressed(key);
        }
        if (key == UiKey.ESCAPE) {
            close.run();
            return true;
        }
        return false;
    }

    @Override
    public boolean charTyped(char c) {
        return renaming >= 0 && nameField.charTyped(c);
    }

    @Override
    public void closed() {
        close.run();
    }
}
