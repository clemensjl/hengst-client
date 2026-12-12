package io.github.clemensjl.hengst.mod.common.shots;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertTrue;
import static org.junit.jupiter.api.Assumptions.assumeTrue;

import io.github.clemensjl.hengst.mod.common.files.IoWorker;
import io.github.clemensjl.hengst.mod.common.platform.UiKey;
import io.github.clemensjl.hengst.mod.common.testutil.FakeCanvas;
import io.github.clemensjl.hengst.mod.common.testutil.FakeImage;
import io.github.clemensjl.hengst.mod.common.testutil.FakePlatform;
import java.awt.image.BufferedImage;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.attribute.FileTime;
import java.util.List;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.io.TempDir;

/** M8 43: the gallery reads only PNG files directly in the screenshot folder, shows them, and deletes or sends nothing. */
class GalleryTest {
    @TempDir Path dir;

    Path shot(String name, long modified) throws IOException {
        Path p = dir.resolve(name);
        Files.write(p, PngThumbnailTest.png(64, 36, BufferedImage.TYPE_INT_RGB, 0xFFFF0000));
        Files.setLastModifiedTime(p, FileTime.fromMillis(modified));
        return p;
    }

    @Test void only_png_files_directly_in_the_folder_are_listed_newest_first() throws IOException {
        shot("2026-12-01_10.00.00.png", 1000);
        shot("2026-12-02_10.00.00.png", 3000);
        shot("B.PNG", 2000);
        Files.write(dir.resolve("notes.txt"), new byte[] {1});
        Files.createDirectories(dir.resolve("sub.png"));
        Files.write(Files.createDirectories(dir.resolve("deeper")).resolve("x.png"), new byte[] {1});
        List<ScreenshotLibrary.Shot> shots = ScreenshotLibrary.list(dir);
        assertEquals(3, shots.size());
        assertEquals("2026-12-02_10.00.00.png", shots.get(0).name());
        assertEquals("B.PNG", shots.get(1).name());
    }

    @Test void a_linked_file_is_not_listed() throws IOException {
        Path outside = Files.createTempFile("hengst-outside", ".png");
        try {
            try {
                Files.createSymbolicLink(dir.resolve("link.png"), outside);
            } catch (IOException | UnsupportedOperationException | SecurityException e) {
                assumeTrue(false, "symbolic links need a privilege here");
            }
            assertTrue(ScreenshotLibrary.list(dir).isEmpty());
        } finally {
            Files.deleteIfExists(outside);
        }
    }

    @Test void the_list_is_bounded_and_a_missing_folder_is_empty() throws IOException {
        assertTrue(ScreenshotLibrary.list(dir.resolve("missing")).isEmpty());
        assertTrue(ScreenshotLibrary.list(null).isEmpty());
        for (int i = 0; i < ScreenshotLibrary.MAX_FILES + 3; i++) Files.write(dir.resolve("s" + i + ".png"), new byte[] {1});
        assertEquals(ScreenshotLibrary.MAX_FILES, ScreenshotLibrary.list(dir).size());
    }

    @Test void display_names_are_cleaned() throws IOException {
        shot("a‮bc.png", 1000);
        assertEquals("abc.png", ScreenshotLibrary.list(dir).get(0).name());
    }

    GalleryScreen open(FakePlatform platform, boolean[] closed) {
        platform.screenshotsDir = dir;
        return new GalleryScreen(platform, IoWorker.direct(), key -> key, () -> closed[0] = true);
    }

    @Test void the_gallery_shows_thumbnails_opens_one_and_frees_every_texture_on_close() throws IOException {
        shot("one.png", 1000);
        shot("two.png", 2000);
        FakePlatform platform = new FakePlatform(dir);
        boolean[] closed = {false};
        GalleryScreen screen = open(platform, closed);
        FakeCanvas c = new FakeCanvas();
        screen.render(c, 0, 0, 0f);
        screen.render(c, 0, 0, 0f);
        assertEquals(2, platform.images.size(), c.calls.toString());
        for (FakeImage img : platform.images) assertEquals(1, img.uploads);
        String all = String.join("\n", c.calls);
        assertTrue(all.contains("two.png"), all);
        assertFalse(all.toLowerCase().contains("delete"), "nothing to delete");
        int[] cell = screen.cellOf(0);
        assertTrue(screen.mouseClicked(cell[0] + 2, cell[1] + 2, 0));
        c = new FakeCanvas();
        screen.render(c, 0, 0, 0f);
        assertTrue(String.join("\n", c.calls).contains("two.png"), "the detail view names the file");
        assertTrue(screen.keyPressed(UiKey.ESCAPE, false, false));
        assertFalse(closed[0], "escape leaves the detail view first");
        screen.keyPressed(UiKey.ESCAPE, false, false);
        assertTrue(closed[0]);
        screen.closed();
        for (FakeImage img : platform.images) assertTrue(img.closed, img + " is released");
        assertTrue(Files.exists(dir.resolve("one.png")) && Files.exists(dir.resolve("two.png")));
    }

    @Test void a_broken_screenshot_shows_a_placeholder_and_stops_nothing() throws IOException {
        Files.write(dir.resolve("broken.png"), "nope".getBytes());
        shot("good.png", 5000);
        FakePlatform platform = new FakePlatform(dir);
        GalleryScreen screen = open(platform, new boolean[1]);
        FakeCanvas c = new FakeCanvas();
        screen.render(c, 0, 0, 0f);
        assertEquals(1, platform.images.size());
        assertTrue(String.join("\n", c.calls).contains("broken.png"));
    }

    @Test void paging_through_the_gallery_always_leaves_room_for_a_save() throws Exception {
        for (int i = 0; i < 60; i++) shot("s" + i + ".png", 1000 + i);
        IoWorker io = new IoWorker();
        java.util.concurrent.CountDownLatch release = new java.util.concurrent.CountDownLatch(1);
        try {
            FakePlatform platform = new FakePlatform(dir);
            platform.screenshotsDir = dir;
            GalleryScreen screen = new GalleryScreen(platform, io, key -> key, () -> { });
            FakeCanvas c = new FakeCanvas();
            for (int i = 0; i < 200 && !String.join("\n", c.calls).contains("s59.png"); i++) {
                c = new FakeCanvas();
                screen.render(c, 0, 0, 0f); // waits for the list
                Thread.sleep(5);
            }
            // hold the file thread, then turn pages: every page asks for its thumbnails
            java.util.concurrent.CountDownLatch started = new java.util.concurrent.CountDownLatch(1);
            assertTrue(io.submit(() -> {
                started.countDown();
                try {
                    release.await(10, java.util.concurrent.TimeUnit.SECONDS);
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                }
            }));
            assertTrue(started.await(5, java.util.concurrent.TimeUnit.SECONDS));
            for (int p = 0; p < 5; p++) {
                screen.render(new FakeCanvas(), 0, 0, 0f);
                screen.keyPressed(UiKey.RIGHT, false, false);
            }
            screen.render(new FakeCanvas(), 0, 0, 0f);
            int free = 0;
            while (io.submit(() -> { })) free++;
            assertTrue(free >= IoWorker.QUEUE - IoWorker.BULK, "room for saves and loads: " + free);
            screen.closed();
        } finally {
            release.countDown();
            io.shutdown(2000);
        }
    }

    @Test void without_a_folder_the_gallery_says_so() {
        FakePlatform platform = new FakePlatform(dir);
        GalleryScreen screen = new GalleryScreen(platform, IoWorker.direct(), key -> key, () -> { });
        FakeCanvas c = new FakeCanvas();
        screen.render(c, 0, 0, 0f);
        assertTrue(String.join("\n", c.calls).contains("hengst.screenshots.empty"));
    }
}
