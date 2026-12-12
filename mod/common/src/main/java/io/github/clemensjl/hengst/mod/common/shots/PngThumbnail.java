package io.github.clemensjl.hengst.mod.common.shots;

import java.io.IOException;
import java.util.zip.CRC32;
import java.util.zip.DataFormatException;
import java.util.zip.Inflater;

/**
 * A small PNG decoder for screenshot thumbnails (feature 43). The files in the screenshot folder are foreign input, so
 * it decodes only what the game writes and refuses the rest with an {@link IOException}: 8 bits per channel, grey,
 * RGB, palette, grey with alpha or RGBA, no interlace, every chunk's CRC checked, at most {@link #MAX_SIDE} pixels a
 * side and {@link #MAX_PIXELS} in all, at most {@link #MAX_IDAT} bytes of image data, read in place from the file
 * (never copied). The image data is inflated row by row into two row buffers and must end exactly
 * where the header says (a compression bomb stops after the expected size). The picture is sampled (nearest pixel)
 * into at most {@code maxW x maxH}, never enlarged. Runs on the file thread; no AWT, no ImageIO.
 */
public final class PngThumbnail {
    public static final int MAX_SIDE = 16384;
    /**
     * 4096 x 4096: every pixel is read once, so this bounds the work of one thumbnail (at most 64 MiB of rows to
     * inflate and unfilter). Screenshots up to 5K (5120 x 2880) fit; larger pictures show the placeholder and their
     * name.
     */
    public static final long MAX_PIXELS = 4096L * 4096L;
    /** The image data of one file in all, below the file limit of the screenshot folder. */
    public static final int MAX_IDAT = 24 << 20;
    private static final byte[] SIGNATURE = {(byte) 0x89, 'P', 'N', 'G', 13, 10, 26, 10};

    /** A decoded thumbnail: ARGB pixels row by row, and the size of the source picture. */
    public static final class Thumb {
        private final int width;
        private final int height;
        private final int sourceWidth;
        private final int sourceHeight;
        private final int[] argb;

        Thumb(int width, int height, int sourceWidth, int sourceHeight, int[] argb) {
            this.width = width;
            this.height = height;
            this.sourceWidth = sourceWidth;
            this.sourceHeight = sourceHeight;
            this.argb = argb;
        }

        public int width() {
            return width;
        }

        public int height() {
            return height;
        }

        public int sourceWidth() {
            return sourceWidth;
        }

        public int sourceHeight() {
            return sourceHeight;
        }

        public int[] argb() {
            return argb;
        }
    }

    private PngThumbnail() {}

    public static Thumb decode(byte[] png, int maxW, int maxH) throws IOException {
        if (png == null || png.length < SIGNATURE.length + 12) {
            throw new IOException("not a PNG");
        }
        for (int i = 0; i < SIGNATURE.length; i++) {
            if (png[i] != SIGNATURE[i]) {
                throw new IOException("not a PNG");
            }
        }
        int pos = SIGNATURE.length;
        int w = 0;
        int h = 0;
        int colorType = -1;
        int[] palette = null;
        Idat idat = new Idat(png);
        boolean header = false;
        boolean end = false;
        CRC32 crc = new CRC32();
        while (!end) {
            if (pos + 12 > png.length) {
                throw new IOException("truncated");
            }
            int len = readInt(png, pos);
            if (len < 0 || len > png.length - pos - 12) {
                throw new IOException("truncated chunk");
            }
            int typeAt = pos + 4;
            int dataAt = pos + 8;
            crc.reset();
            crc.update(png, typeAt, 4 + len);
            if ((int) crc.getValue() != readInt(png, dataAt + len)) {
                throw new IOException("bad CRC");
            }
            String type = new String(png, typeAt, 4, java.nio.charset.StandardCharsets.ISO_8859_1);
            if (!header && !type.equals("IHDR")) {
                throw new IOException("no header");
            }
            switch (type) {
                case "IHDR":
                    if (header || len != 13) {
                        throw new IOException("bad header");
                    }
                    header = true;
                    w = readInt(png, dataAt);
                    h = readInt(png, dataAt + 4);
                    int depth = png[dataAt + 8] & 0xFF;
                    colorType = png[dataAt + 9] & 0xFF;
                    if (w <= 0 || h <= 0 || w > MAX_SIDE || h > MAX_SIDE || (long) w * h > MAX_PIXELS) {
                        throw new IOException("unsupported size");
                    }
                    if (depth != 8 || channels(colorType) == 0) {
                        throw new IOException("unsupported format");
                    }
                    if (png[dataAt + 10] != 0 || png[dataAt + 11] != 0 || png[dataAt + 12] != 0) {
                        throw new IOException("unsupported compression, filter or interlace");
                    }
                    break;
                case "PLTE":
                    if (len % 3 != 0 || len == 0 || len > 768) {
                        throw new IOException("bad palette");
                    }
                    palette = new int[256];
                    for (int i = 0; i < len / 3; i++) {
                        int at = dataAt + i * 3;
                        palette[i] = 0xFF000000 | (png[at] & 0xFF) << 16 | (png[at + 1] & 0xFF) << 8 | (png[at + 2] & 0xFF);
                    }
                    break;
                case "IDAT":
                    idat.add(dataAt, len);
                    break;
                case "IEND":
                    end = true;
                    break;
                default:
                    if (Character.isUpperCase(type.charAt(0))) {
                        throw new IOException("unknown critical chunk");
                    }
            }
            pos = dataAt + len + 4;
        }
        if (colorType == 3 && palette == null) {
            throw new IOException("palette missing");
        }
        return sample(idat, w, h, colorType, palette, maxW, maxH);
    }

    private static int channels(int colorType) {
        switch (colorType) {
            case 0: return 1;
            case 2: return 3;
            case 3: return 1;
            case 4: return 2;
            case 6: return 4;
            default: return 0;
        }
    }

    private static Thumb sample(Idat data, int w, int h, int colorType, int[] palette, int maxW, int maxH)
            throws IOException {
        double scale = Math.min(1.0, Math.min((double) maxW / w, (double) maxH / h));
        int tw = Math.max(1, (int) Math.round(w * scale));
        int th = Math.max(1, (int) Math.round(h * scale));
        int[] out = new int[tw * th];
        int[] srcCol = new int[tw];
        for (int x = 0; x < tw; x++) {
            srcCol[x] = (int) (((2L * x + 1) * w) / (2L * tw));
        }
        int bpp = channels(colorType);
        int stride = w * bpp;
        byte[] prev = new byte[stride];
        byte[] cur = new byte[stride];
        byte[] filter = new byte[1];
        Inflater inf = new Inflater();
        try {
            data.feed(inf);
            int nextTarget = 0;
            for (int y = 0; y < h; y++) {
                fill(inf, data, filter, 1);
                fill(inf, data, cur, stride);
                unfilter(filter[0] & 0xFF, cur, prev, bpp);
                while (nextTarget < th && (int) (((2L * nextTarget + 1) * h) / (2L * th)) == y) {
                    int base = nextTarget * tw;
                    for (int x = 0; x < tw; x++) {
                        out[base + x] = pixel(cur, srcCol[x] * bpp, colorType, palette);
                    }
                    nextTarget++;
                }
                byte[] t = prev;
                prev = cur;
                cur = t;
            }
            if (!inf.finished()) {
                int r = inf.inflate(filter, 0, 1);
                while (r == 0 && inf.needsInput() && data.feed(inf)) {
                    r = inf.inflate(filter, 0, 1);
                }
                if (r > 0) {
                    throw new IOException("more image data than the header says");
                }
            }
        } catch (DataFormatException e) {
            throw new IOException("bad image data");
        } finally {
            inf.end();
        }
        return new Thumb(tw, th, w, h, out);
    }

    private static void fill(Inflater inf, Idat idat, byte[] buf, int len) throws IOException, DataFormatException {
        int n = 0;
        while (n < len) {
            int r = inf.inflate(buf, n, len - n);
            if (r == 0) {
                if (inf.needsInput() && idat.feed(inf)) {
                    continue;
                }
                if (inf.finished() || inf.needsInput() || inf.needsDictionary()) {
                    throw new IOException("image data ends early");
                }
            }
            n += r;
        }
    }

    /**
     * Where the IDAT chunks lie in the file: the inflater reads them in place, one after the other, so the image data
     * is never copied (the memory of a decode is the file plus two rows).
     */
    private static final class Idat {
        private final byte[] png;
        private int[] at = new int[8];
        private int[] len = new int[8];
        private int count;
        private int next;
        private long total;

        Idat(byte[] png) {
            this.png = png;
        }

        void add(int offset, int length) throws IOException {
            total += length;
            if (total > MAX_IDAT) {
                throw new IOException("too much image data");
            }
            if (count == at.length) {
                at = java.util.Arrays.copyOf(at, count * 2);
                len = java.util.Arrays.copyOf(len, count * 2);
            }
            at[count] = offset;
            len[count] = length;
            count++;
        }

        /** Gives the inflater the next chunk; false if there is none. */
        boolean feed(Inflater inf) {
            while (next < count) {
                int i = next++;
                if (len[i] > 0) {
                    inf.setInput(png, at[i], len[i]);
                    return true;
                }
            }
            return false;
        }
    }

    private static void unfilter(int type, byte[] cur, byte[] prev, int bpp) throws IOException {
        int n = cur.length;
        switch (type) {
            case 0:
                return;
            case 1:
                for (int i = bpp; i < n; i++) cur[i] += cur[i - bpp];
                return;
            case 2:
                for (int i = 0; i < n; i++) cur[i] += prev[i];
                return;
            case 3:
                for (int i = 0; i < n; i++) {
                    int a = i >= bpp ? cur[i - bpp] & 0xFF : 0;
                    cur[i] += (byte) ((a + (prev[i] & 0xFF)) >>> 1);
                }
                return;
            case 4:
                for (int i = 0; i < n; i++) {
                    int a = i >= bpp ? cur[i - bpp] & 0xFF : 0;
                    int b = prev[i] & 0xFF;
                    int c = i >= bpp ? prev[i - bpp] & 0xFF : 0;
                    int p = a + b - c;
                    int pa = Math.abs(p - a);
                    int pb = Math.abs(p - b);
                    int pc = Math.abs(p - c);
                    cur[i] += (byte) (pa <= pb && pa <= pc ? a : pb <= pc ? b : c);
                }
                return;
            default:
                throw new IOException("bad filter");
        }
    }

    private static int pixel(byte[] row, int at, int colorType, int[] palette) {
        switch (colorType) {
            case 0: {
                int g = row[at] & 0xFF;
                return 0xFF000000 | g << 16 | g << 8 | g;
            }
            case 2:
                return 0xFF000000 | (row[at] & 0xFF) << 16 | (row[at + 1] & 0xFF) << 8 | (row[at + 2] & 0xFF);
            case 3:
                return palette[row[at] & 0xFF];
            case 4: {
                int g = row[at] & 0xFF;
                return (row[at + 1] & 0xFF) << 24 | g << 16 | g << 8 | g;
            }
            default:
                return (row[at + 3] & 0xFF) << 24 | (row[at] & 0xFF) << 16 | (row[at + 1] & 0xFF) << 8
                        | (row[at + 2] & 0xFF);
        }
    }

    private static int readInt(byte[] b, int at) {
        return (b[at] & 0xFF) << 24 | (b[at + 1] & 0xFF) << 16 | (b[at + 2] & 0xFF) << 8 | (b[at + 3] & 0xFF);
    }
}
