package io.github.clemensjl.hengst.mod.common.files;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.NoSuchFileException;
import java.nio.file.Path;
import java.nio.file.attribute.BasicFileAttributes;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.Locale;

/**
 * File names and paths for the files the mod writes itself (M8: waypoint files). Server names, world names and
 * dimensions come from outside and never become part of a name: a file is named by a hash of them. Every name is
 * checked against a narrow pattern, and every path must stay directly inside its fixed folder. A folder or file the
 * mod creates or writes is refused if it is a link of any kind ({@link #linked}: symbolic link, NTFS junction or other
 * reparse point, or a real place outside its parent); folders above the given base are not checked. Any thread.
 */
public final class SafeFiles {
    /** The longest file name the mod uses. */
    public static final int MAX_NAME = 64;
    private static final String[] RESERVED = {"con", "prn", "aux", "nul", "clock$"};

    private SafeFiles() {}

    /** 32 hex characters of SHA-256 over kind, a zero character and the key, then ".json". */
    public static String hashedName(String kind, String key) {
        try {
            MessageDigest sha = MessageDigest.getInstance("SHA-256");
            byte[] d = sha.digest((kind + '\u0000' + key).getBytes(StandardCharsets.UTF_8));
            StringBuilder sb = new StringBuilder(37);
            for (int i = 0; i < 16; i++) {
                sb.append(Character.forDigit((d[i] >> 4) & 0xF, 16)).append(Character.forDigit(d[i] & 0xF, 16));
            }
            return sb.append(".json").toString();
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException("SHA-256 missing", e); // every Java runtime has it
        }
    }

    /**
     * Whether a name may be used as a file name: 1 to {@link #MAX_NAME} of {@code a-z 0-9 . _ -} (so no separator,
     * drive, UNC path or colon), not starting with a dot, no "..", not ending with a dot or a space, and not a
     * reserved Windows device name (CON, PRN, AUX, NUL, COM1-9, LPT1-9), with or without an extension.
     */
    public static boolean safeName(String name) {
        if (name == null || name.isEmpty() || name.length() > MAX_NAME || name.charAt(0) == '.'
                || name.contains("..") || name.endsWith(".")) {
            return false;
        }
        for (int i = 0; i < name.length(); i++) {
            char c = name.charAt(i);
            boolean ok = (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || c == '.' || c == '_' || c == '-';
            if (!ok) {
                return false;
            }
        }
        int dot = name.indexOf('.');
        String base = (dot < 0 ? name : name.substring(0, dot)).toLowerCase(Locale.ROOT);
        for (String r : RESERVED) {
            if (base.equals(r)) {
                return false;
            }
        }
        if (base.length() == 4 && (base.startsWith("com") || base.startsWith("lpt"))
                && base.charAt(3) >= '0' && base.charAt(3) <= '9') {
            return false;
        }
        return true;
    }

    /**
     * The file {@code name} directly inside {@code dir}: refused (IOException) if the name is not safe, if the result
     * would not sit directly in the folder, or if the folder or the file is a symbolic link.
     */
    public static Path inside(Path dir, String name) throws IOException {
        if (!safeName(name)) {
            throw new IOException("refused file name");
        }
        Path base = dir.toAbsolutePath().normalize();
        Path p = base.resolve(name).normalize();
        if (!base.equals(p.getParent())) {
            throw new IOException("refused path outside its folder");
        }
        if (linked(base) || linked(p)) {
            throw new IOException("refused link");
        }
        return p;
    }

    /**
     * Whether an existing entry is a link of any kind: a symbolic link; another reparse point such as an NTFS junction
     * (Java reports those as "other", neither link nor plain file or folder: {@code WindowsFileAttributes.isOther});
     * or an entry whose real place ({@link Path#toRealPath}, which resolves junctions on Windows) is not directly in
     * its parent's real place. False for a missing entry. Links further up, in the folders the game itself was given,
     * are the player's choice and are not checked.
     */
    public static boolean linked(Path p) throws IOException {
        Path abs = p.toAbsolutePath().normalize();
        BasicFileAttributes a;
        try {
            a = Files.readAttributes(abs, BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS);
        } catch (NoSuchFileException e) {
            return false;
        }
        if (a.isSymbolicLink() || a.isOther()) {
            return true;
        }
        Path parent = abs.getParent();
        return parent != null && !sitsDirectlyIn(parent.toRealPath(), abs.toRealPath());
    }

    /** Whether {@code realSelf} lies directly in {@code realParent} (both real paths). */
    static boolean sitsDirectlyIn(Path realParent, Path realSelf) {
        Path p = realSelf.getParent();
        return p != null && p.equals(realParent);
    }

    /**
     * The folder {@code base/first/second}, created if missing. Both names must be safe; neither the base nor a part
     * may be a symbolic link or something other than a folder.
     */
    public static Path folder(Path base, String first, String second) throws IOException {
        Path a = inside(base, first);
        Path b = inside(a, second);
        for (Path p : new Path[] {a, b}) {
            if (Files.exists(p, LinkOption.NOFOLLOW_LINKS)) {
                if (!Files.isDirectory(p, LinkOption.NOFOLLOW_LINKS) || linked(p)) {
                    throw new IOException("refused: not a plain folder");
                }
            } else {
                Files.createDirectory(p);
            }
        }
        return b;
    }
}
