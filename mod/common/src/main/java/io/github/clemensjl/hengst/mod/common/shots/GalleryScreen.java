package io.github.clemensjl.hengst.mod.common.shots;

import io.github.clemensjl.hengst.mod.common.files.IoWorker;
import io.github.clemensjl.hengst.mod.common.platform.Canvas;
import io.github.clemensjl.hengst.mod.common.platform.DynamicImage;
import io.github.clemensjl.hengst.mod.common.platform.Platform;
import io.github.clemensjl.hengst.mod.common.platform.UiKey;
import io.github.clemensjl.hengst.mod.common.platform.UiScreen;
import java.nio.file.Path;
import java.util.Collections;
import java.util.List;
import java.util.concurrent.ConcurrentLinkedQueue;
import java.util.function.Function;

/**
 * Screenshot gallery (feature 43): a page of thumbnails of the game's screenshot folder, a click shows one larger with
 * its name and size. Listing and decoding run on the {@link IoWorker}; textures are made on the render thread from the
 * results, only for the page shown (at most {@link #MAX_TEXTURES} at once) and all released when the page changes or
 * the screen closes. Read only: no delete, no rename, no upload, no clipboard. File names are drawn as cleaned plain
 * text.
 */
public final class GalleryScreen implements UiScreen {
    public static final int THUMB_W = 128;
    public static final int THUMB_H = 72;
    public static final int DETAIL_W = 384;
    public static final int DETAIL_H = 216;
    public static final int MAX_TEXTURES = 48;
    private static final int GAP = 8;
    private static final int TOP = 24;
    private static final int BOTTOM = 28;
    private static final int TEXT = 0xFFFFFFFF;
    private static final int DIM = 0xFFA0A0A0;
    private static final int CELL_BG = 0xFF202020;
    private static final int BUTTON_BG = 0xFF404040;

    private static final class Decoded {
        final int index;
        final boolean detail;
        final PngThumbnail.Thumb thumb; // null: broken

        Decoded(int index, boolean detail, PngThumbnail.Thumb thumb) {
            this.index = index;
            this.detail = detail;
            this.thumb = thumb;
        }
    }

    private final Platform platform;
    private final IoWorker io;
    private final Function<String, String> i18n;
    private final Runnable close;
    private final ConcurrentLinkedQueue<List<ScreenshotLibrary.Shot>> listed =
            new ConcurrentLinkedQueue<List<ScreenshotLibrary.Shot>>();
    private final ConcurrentLinkedQueue<Decoded> decoded = new ConcurrentLinkedQueue<Decoded>();

    private List<ScreenshotLibrary.Shot> shots;
    private int page;
    private int perPage = 1;
    private int cols = 1;
    private int width = 320;
    private int height = 240;
    private DynamicImage[] thumbs = new DynamicImage[0];
    private int[][] thumbSize = new int[0][];
    private boolean[] requested = new boolean[0];
    private boolean[] broken = new boolean[0];
    private int detail = -1;
    private DynamicImage detailImage;
    private PngThumbnail.Thumb detailThumb;
    private boolean detailRequested;
    private boolean detailBroken;
    private boolean released;
    // Bumped when the page changes or the screen closes; a decode task of an older generation does nothing.
    private volatile int generation;

    public GalleryScreen(Platform platform, IoWorker io, Function<String, String> i18n, Runnable close) {
        this.platform = platform;
        this.io = io;
        this.i18n = i18n;
        this.close = close;
        Path dir = platform.screenshotsDir();
        if (dir == null || !io.submit(() -> listed.add(ScreenshotLibrary.list(dir)))) {
            shots = Collections.emptyList();
        }
    }

    private void layout(Canvas c) {
        width = c.width();
        height = c.height();
        cols = Math.max(1, (width - 2 * GAP) / (THUMB_W + GAP));
        int rows = Math.max(1, (height - TOP - BOTTOM) / (THUMB_H + GAP + c.fontHeight()));
        perPage = Math.min(MAX_TEXTURES - 1, cols * rows);
    }

    private int pages() {
        return shots == null || shots.isEmpty() ? 1 : (shots.size() + perPage - 1) / perPage;
    }

    /** x, y, w, h of cell {@code i} on the current page. */
    public int[] cellOf(int i) {
        int col = i % cols;
        int row = i / cols;
        int left = (width - cols * (THUMB_W + GAP) + GAP) / 2;
        return new int[] {left + col * (THUMB_W + GAP), TOP + row * (THUMB_H + GAP + 10), THUMB_W, THUMB_H};
    }

    @Override
    public void render(Canvas c, int mouseX, int mouseY, float partialTick) {
        if (released) {
            return;
        }
        int before = perPage;
        layout(c);
        List<ScreenshotLibrary.Shot> l = listed.poll();
        if (l != null) {
            shots = l;
            page = 0;
            resetPage();
        } else if (before != perPage && shots != null) {
            page = Math.min(page, pages() - 1);
            resetPage();
        }
        requestPage();
        takeDecoded();
        c.fill(0, 0, width, height, 0xC0000000);
        c.text(i18n.apply("hengst.screenshots.title"), GAP, 8, TEXT, true);
        if (shots == null) {
            return;
        }
        if (shots.isEmpty()) {
            c.text(i18n.apply("hengst.screenshots.empty"), GAP, TOP + 4, DIM, false);
            return;
        }
        if (detail >= 0) {
            renderDetail(c);
            return;
        }
        int first = page * perPage;
        for (int i = 0; i < perPage && first + i < shots.size(); i++) {
            int[] r = cellOf(i);
            c.fill(r[0], r[1], r[0] + r[2], r[1] + r[3], CELL_BG);
            if (i < thumbs.length && thumbs[i] != null) {
                int tw = thumbSize[i][0];
                int th = thumbSize[i][1];
                c.image(thumbs[i], r[0] + (r[2] - tw) / 2, r[1] + (r[3] - th) / 2, tw, th);
            } else if (i < broken.length && broken[i]) {
                c.text(i18n.apply("hengst.screenshots.broken"), r[0] + 4, r[1] + 4, DIM, false);
            }
            c.text(fit(c, shots.get(first + i).name(), r[2]), r[0], r[1] + r[3] + 1, DIM, false);
        }
        String pageText = (page + 1) + " / " + pages();
        int y = height - BOTTOM + 8;
        button(c, i18n.apply("hengst.page.previous"), GAP, y);
        c.text(pageText, (width - c.textWidth(pageText)) / 2, y + 2, TEXT, false);
        String next = i18n.apply("hengst.page.next");
        button(c, next, width - GAP - c.textWidth(next) - 8, y);
    }

    private void button(Canvas c, String label, int x, int y) {
        c.fill(x, y, x + c.textWidth(label) + 8, y + c.fontHeight() + 4, BUTTON_BG);
        c.text(label, x + 4, y + 2, TEXT, false);
    }

    private static String fit(Canvas c, String s, int w) {
        if (c.textWidth(s) <= w) {
            return s;
        }
        int n = s.length();
        while (n > 1 && c.textWidth(s.substring(0, n) + "...") > w) {
            n--;
        }
        return s.substring(0, n) + "...";
    }

    private void renderDetail(Canvas c) {
        ScreenshotLibrary.Shot s = shots.get(detail);
        int maxW = width - 2 * GAP;
        int maxH = height - TOP - BOTTOM - 12;
        if (detailImage != null) {
            double k = Math.min(1.0, Math.min((double) maxW / detailThumb.width(), (double) maxH / detailThumb.height()));
            int w = Math.max(1, (int) (detailThumb.width() * k));
            int h = Math.max(1, (int) (detailThumb.height() * k));
            c.image(detailImage, (width - w) / 2, TOP, w, h);
            c.text(s.name() + "  " + detailThumb.sourceWidth() + " x " + detailThumb.sourceHeight(),
                    GAP, height - BOTTOM + 8, TEXT, false);
        } else {
            if (detailBroken) {
                c.text(i18n.apply("hengst.screenshots.broken"), GAP, TOP + 4, DIM, false);
            }
            c.text(s.name(), GAP, height - BOTTOM + 8, TEXT, false);
        }
    }

    /** Work asked for earlier is not wanted any more: it is dropped from the file thread or skipped when it runs. */
    private void forgetRequests() {
        generation++;
        io.dropBulk();
    }

    private void resetPage() {
        forgetRequests();
        closeThumbs();
        thumbs = new DynamicImage[perPage];
        thumbSize = new int[perPage][];
        requested = new boolean[perPage];
        broken = new boolean[perPage];
    }

    private void requestPage() {
        if (shots == null) {
            return;
        }
        final int gen = generation;
        if (detail >= 0) {
            if (!detailRequested) {
                final ScreenshotLibrary.Shot s = shots.get(detail);
                final int index = detail;
                detailRequested = io.submitBulk(() -> {
                    if (gen == generation) {
                        decoded.add(new Decoded(index, true, decode(s, DETAIL_W, DETAIL_H)));
                    }
                });
            }
            return;
        }
        int first = page * perPage;
        for (int i = 0; i < requested.length && first + i < shots.size(); i++) {
            if (!requested[i]) {
                final ScreenshotLibrary.Shot s = shots.get(first + i);
                final int index = first + i;
                requested[i] = io.submitBulk(() -> {
                    if (gen == generation) {
                        decoded.add(new Decoded(index, false, decode(s, THUMB_W, THUMB_H)));
                    }
                });
                if (!requested[i]) {
                    return; // the file thread is busy: ask again next frame
                }
            }
        }
    }

    private static PngThumbnail.Thumb decode(ScreenshotLibrary.Shot s, int w, int h) {
        try {
            return PngThumbnail.decode(ScreenshotLibrary.read(s), w, h);
        } catch (java.io.IOException | RuntimeException | OutOfMemoryError e) {
            return null;
        }
    }

    private void takeDecoded() {
        for (Decoded d = decoded.poll(); d != null; d = decoded.poll()) {
            if (d.detail) {
                if (d.index != detail || detailImage != null) {
                    continue;
                }
                if (d.thumb == null) {
                    detailBroken = true;
                    continue;
                }
                detailImage = image(d.thumb);
                detailThumb = d.thumb;
                detailBroken = detailImage == null;
                continue;
            }
            int slot = d.index - page * perPage;
            if (slot < 0 || slot >= thumbs.length || thumbs[slot] != null) {
                continue; // a result for another page
            }
            if (d.thumb == null) {
                broken[slot] = true;
                continue;
            }
            thumbs[slot] = image(d.thumb);
            thumbSize[slot] = new int[] {d.thumb.width(), d.thumb.height()};
            broken[slot] = thumbs[slot] == null;
        }
    }

    private DynamicImage image(PngThumbnail.Thumb t) {
        DynamicImage img = platform.createImage(t.width(), t.height());
        if (img != null) {
            img.upload(t.argb());
        }
        return img;
    }

    private void closeThumbs() {
        for (int i = 0; i < thumbs.length; i++) {
            if (thumbs[i] != null) {
                thumbs[i].close();
                thumbs[i] = null;
            }
        }
    }

    private void closeDetail() {
        if (detailImage != null) {
            detailImage.close();
        }
        detailImage = null;
        detailThumb = null;
        detail = -1;
        detailRequested = false;
        detailBroken = false;
    }

    private void turn(int delta) {
        if (shots == null || detail >= 0) {
            return;
        }
        int p = Math.max(0, Math.min(pages() - 1, page + delta));
        if (p != page) {
            page = p;
            resetPage();
        }
    }

    @Override
    public boolean mouseClicked(int mouseX, int mouseY, int button) {
        if (shots == null || shots.isEmpty() || released) {
            return false;
        }
        if (detail >= 0) {
            closeDetail();
            return true;
        }
        int y = height - BOTTOM + 8;
        if (mouseY >= y && mouseY < y + 14) {
            if (mouseX < width / 3) {
                turn(-1);
                return true;
            }
            if (mouseX > width * 2 / 3) {
                turn(1);
                return true;
            }
        }
        int first = page * perPage;
        for (int i = 0; i < perPage && first + i < shots.size(); i++) {
            int[] r = cellOf(i);
            if (mouseX >= r[0] && mouseX < r[0] + r[2] && mouseY >= r[1] && mouseY < r[1] + r[3]) {
                detail = first + i;
                detailRequested = false;
                return true;
            }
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
        turn(amount > 0 ? -1 : 1);
        return true;
    }

    @Override
    public boolean keyPressed(UiKey key, boolean shift, boolean control) {
        if (key == UiKey.ESCAPE) {
            if (detail >= 0) {
                closeDetail();
            } else {
                close.run();
            }
            return true;
        }
        if (key == UiKey.LEFT || key == UiKey.UP) {
            turn(-1);
            return true;
        }
        if (key == UiKey.RIGHT || key == UiKey.DOWN) {
            turn(1);
            return true;
        }
        return false;
    }

    /** Releases every texture; the screen draws nothing afterwards. Safe to call more than once. */
    public void release() {
        released = true;
        forgetRequests();
        closeThumbs();
        closeDetail();
    }

    @Override
    public void closed() {
        release();
        close.run();
    }
}
