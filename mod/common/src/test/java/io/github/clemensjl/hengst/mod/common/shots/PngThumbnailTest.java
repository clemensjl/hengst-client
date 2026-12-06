package io.github.clemensjl.hengst.mod.common.shots;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import java.awt.image.BufferedImage;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.util.zip.CRC32;
import java.util.zip.Deflater;
import javax.imageio.ImageIO;
import org.junit.jupiter.api.Test;

/** M8 43: a PNG from the screenshot folder is foreign input: bounded in size and work, broken files fail cleanly. */
class PngThumbnailTest {
    static byte[] png(int w, int h, int type, int argb) throws IOException {
        BufferedImage img = new BufferedImage(w, h, type);
        for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) img.setRGB(x, y, x < w / 2 ? argb : 0xFF0000FF);
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        ImageIO.write(img, "png", out);
        return out.toByteArray();
    }

    static byte[] chunk(String type, byte[] data) {
        ByteBuffer b = ByteBuffer.allocate(12 + data.length);
        b.putInt(data.length).put(type.getBytes(java.nio.charset.StandardCharsets.ISO_8859_1)).put(data);
        CRC32 crc = new CRC32();
        crc.update(type.getBytes(java.nio.charset.StandardCharsets.ISO_8859_1));
        crc.update(data);
        b.putInt((int) crc.getValue());
        return b.array();
    }

    static byte[] handmade(int w, int h, int depth, int colorType, int interlace, byte[] raw) {
        ByteBuffer ihdr = ByteBuffer.allocate(13).putInt(w).putInt(h);
        ihdr.put((byte) depth).put((byte) colorType).put((byte) 0).put((byte) 0).put((byte) interlace);
        Deflater d = new Deflater();
        d.setInput(raw);
        d.finish();
        byte[] buf = new byte[raw.length + 1024];
        int n = 0;
        while (!d.finished()) n += d.deflate(buf, n, buf.length - n);
        byte[] idat = java.util.Arrays.copyOf(buf, n);
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        out.writeBytes(new byte[] {(byte) 0x89, 'P', 'N', 'G', 13, 10, 26, 10});
        out.writeBytes(chunk("IHDR", ihdr.array()));
        out.writeBytes(chunk("IDAT", idat));
        out.writeBytes(chunk("IEND", new byte[0]));
        return out.toByteArray();
    }

    @Test void rgb_and_rgba_screenshots_are_scaled_into_the_box() throws IOException {
        for (int type : new int[] {BufferedImage.TYPE_INT_RGB, BufferedImage.TYPE_INT_ARGB}) {
            PngThumbnail.Thumb t = PngThumbnail.decode(png(854, 480, type, 0xFFFF0000), 128, 72);
            assertEquals(128, t.width());
            assertEquals(72, t.height());
            assertEquals(854, t.sourceWidth());
            assertEquals(480, t.sourceHeight());
            assertEquals(0xFFFF0000, t.argb()[10 * 128 + 5], "left half red");
            assertEquals(0xFF0000FF, t.argb()[10 * 128 + 120], "right half blue");
        }
    }

    @Test void the_aspect_ratio_is_kept() throws IOException {
        PngThumbnail.Thumb t = PngThumbnail.decode(png(100, 400, BufferedImage.TYPE_INT_RGB, 0xFF00FF00), 128, 72);
        assertEquals(72, t.height());
        assertEquals(18, t.width());
        PngThumbnail.Thumb small = PngThumbnail.decode(png(10, 5, BufferedImage.TYPE_INT_RGB, 0xFF00FF00), 128, 72);
        assertEquals(10, small.width(), "never enlarged");
    }

    @Test void grey_and_palette_images_decode() throws IOException {
        assertEquals(64, PngThumbnail.decode(png(64, 32, BufferedImage.TYPE_BYTE_GRAY, 0xFFFFFFFF), 128, 72).width());
        assertEquals(64, PngThumbnail.decode(png(64, 32, BufferedImage.TYPE_BYTE_INDEXED, 0xFFFF0000), 128, 72).width());
    }

    @Test void broken_or_unsupported_files_fail_with_an_io_exception() throws IOException {
        byte[] good = png(32, 32, BufferedImage.TYPE_INT_RGB, 0xFFFF0000);
        byte[] badCrc = good.clone();
        badCrc[30] ^= 0x55;
        byte[] truncated = java.util.Arrays.copyOf(good, good.length / 2);
        byte[][] bad = {new byte[0], "not a png".getBytes(), badCrc, truncated,
            handmade(4, 4, 16, 2, 0, new byte[4 * (1 + 4 * 6)]),          // 16 bit
            handmade(4, 4, 8, 2, 1, new byte[4 * (1 + 4 * 3)]),           // interlaced
            handmade(70_000, 1, 8, 2, 0, new byte[1 + 3]),                // too wide
            handmade(4, 4, 8, 2, 0, new byte[3])};                        // too little data
        for (byte[] b : bad) {
            assertThrows(IOException.class, () -> PngThumbnail.decode(b, 128, 72));
        }
    }

    @Test void a_compression_bomb_is_stopped_at_the_expected_size() {
        // Claims 16 x 16 but its data inflates to 64 MiB of zeros.
        byte[] bomb = handmade(16, 16, 8, 2, 0, new byte[64 << 20]);
        assertTrue(bomb.length < 1 << 20);
        assertThrows(IOException.class, () -> PngThumbnail.decode(bomb, 128, 72));
    }
}
