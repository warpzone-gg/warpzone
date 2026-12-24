package gg.warpzone.launcher;

import android.content.ContentResolver;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.os.Build;
import android.provider.DocumentsContract;
import android.provider.OpenableColumns;
import android.provider.Settings;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.EOFException;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.Inet4Address;
import java.net.InetAddress;
import java.net.NetworkInterface;
import java.net.ServerSocket;
import java.net.Socket;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicLong;
import java.util.zip.Deflater;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

import javax.crypto.Cipher;
import javax.crypto.spec.GCMParameterSpec;
import javax.crypto.spec.SecretKeySpec;

/**
 * Game files from this phone to the player's other devices: the sending half
 * of warpzone_core::transfer (crates/core/src/transfer.rs), the receiving
 * half being {@link Transfer}. The player picks a file or a folder (Android's
 * own picker); a file is served as it is, a folder as one zip made in the
 * cache. This phone listens on a TCP port, offers it through the server
 * (PUT /transfers/{id}, renewed every minute, withdrawn when stopped) and
 * serves whoever brings the offer's proof, in AES-256-GCM frames. Only while
 * Warpzone stays open: Android stops a backgrounded app's sockets sooner or
 * later.
 */
final class TransferSend {
    static final long OFFER_FOR_MS = 30 * 60 * 1000L;
    private static final long RENEW_MS = 60 * 1000L;
    private static final int MAX_ENTRIES = 200_000;

    interface Progress {
        void at(String what, long done, long total);
    }

    /** What is served: a picked file (read from its Uri) or a zip made of a picked folder. */
    static final class Prepared {
        Uri uri;
        File temp;
        String name, kind, sha256;
        /** Where the files were found, as the player sees it ("Download/Warpzone/<game>"); null for a pick. */
        String from;
        /** A zip made on the fly: its folder name and files (see {@link #pack}). */
        String dir;
        List<Entry> entries;
        long size;

        InputStream open(Context ctx) throws IOException {
            if (temp != null) return new FileInputStream(temp);
            if (entries != null) {
                final java.io.PipedInputStream in = new java.io.PipedInputStream(1 << 20);
                final java.io.PipedOutputStream out = new java.io.PipedOutputStream(in);
                final Context app = ctx.getApplicationContext();
                new Thread(() -> {
                    try (OutputStream o = out) {
                        writeZip(app, dir, entries, o, null, 0);
                    } catch (IOException ignored) {
                        // the reader went away (stopped, hung up): nothing more to write
                    }
                }, "wz-transfer-zip").start();
                return in;
            }
            InputStream in = ctx.getContentResolver().openInputStream(uri);
            if (in == null) throw new IOException(Tr.t("the file can no longer be read"));
            return in;
        }

        void discard() {
            if (temp != null) temp.delete();
        }
    }

    /** The name a device is shown as: the one set in Android's settings, else the model. */
    static String deviceName(Context ctx) {
        String n = null;
        try {
            n = Settings.Global.getString(ctx.getContentResolver(), "device_name");
        } catch (Exception ignored) {
        }
        if (n == null || n.trim().isEmpty()) {
            String m = Build.MODEL == null ? "" : Build.MODEL.trim();
            String man = Build.MANUFACTURER == null ? "" : Build.MANUFACTURER.trim();
            n = m.toLowerCase(Locale.ROOT).startsWith(man.toLowerCase(Locale.ROOT)) ? m : (man + " " + m).trim();
        }
        StringBuilder b = new StringBuilder();
        for (char c : n.trim().toCharArray()) if (!Character.isISOControl(c) && b.length() < 40) b.append(c);
        return b.length() == 0 ? "Android" : b.toString();
    }

    private static String sha(InputStream in, long[] count, Progress p, String what, long total) throws Exception {
        MessageDigest h = MessageDigest.getInstance("SHA-256");
        byte[] buf = new byte[1 << 16];
        long done = 0, shown = 0;
        int n;
        while ((n = in.read(buf)) > 0) {
            h.update(buf, 0, n);
            done += n;
            if (done - shown > (4 << 20)) {
                shown = done;
                p.at(what, done, total);
            }
        }
        count[0] = done;
        return Util.hex(h.digest());
    }

    private static String plainName(String s) {
        String n = Transfer.safe(s == null ? "" : s).trim();
        if (n.length() > 120) n = n.substring(0, 120);
        return n.isEmpty() ? "data" : n;
    }

    /** A picked file ({@code ACTION_OPEN_DOCUMENT}): hashed where it is, not copied. */
    static Prepared prepareFile(Context ctx, Uri uri, Progress p) throws Exception {
        ContentResolver r = ctx.getContentResolver();
        String name = null;
        long size = -1;
        try (Cursor c = r.query(uri, new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE}, null, null, null)) {
            if (c != null && c.moveToFirst()) {
                name = c.getString(0);
                if (!c.isNull(1)) size = c.getLong(1);
            }
        }
        if (name == null) name = uri.getLastPathSegment();
        Prepared pr = new Prepared();
        pr.uri = uri;
        pr.kind = "file";
        pr.name = plainName(name);
        long[] n = new long[1];
        try (InputStream in = pr.open(ctx)) {
            pr.sha256 = sha(in, n, p, Tr.f("Checking {0}…", pr.name), size);
        }
        pr.size = n[0];
        return pr;
    }

    static final class Entry {
        final Uri uri;
        final String rel;
        final long size;

        Entry(Uri uri, String rel, long size) {
            this.uri = uri;
            this.rel = rel;
            this.size = size;
        }
    }

    private static void list(ContentResolver r, Uri tree, String docId, String rel, List<Entry> out) throws IOException {
        Uri kids = DocumentsContract.buildChildDocumentsUriUsingTree(tree, docId);
        List<String[]> rows = new ArrayList<>();
        try (Cursor c = r.query(kids, new String[]{DocumentsContract.Document.COLUMN_DOCUMENT_ID,
                DocumentsContract.Document.COLUMN_DISPLAY_NAME, DocumentsContract.Document.COLUMN_MIME_TYPE,
                DocumentsContract.Document.COLUMN_SIZE}, null, null, null)) {
            if (c == null) throw new IOException(Tr.t("the folder can no longer be read"));
            while (c.moveToNext()) rows.add(new String[]{c.getString(0), c.getString(1), c.getString(2), c.isNull(3) ? "0" : c.getString(3)});
        }
        Collections.sort(rows, (a, b) -> String.valueOf(a[1]).compareTo(String.valueOf(b[1])));
        for (String[] row : rows) {
            String name = plainName(row[1]);
            String sub = rel.isEmpty() ? name : rel + "/" + name;
            if (DocumentsContract.Document.MIME_TYPE_DIR.equals(row[2])) list(r, tree, row[0], sub, out);
            else out.add(new Entry(DocumentsContract.buildDocumentUriUsingTree(tree, row[0]), sub, Long.parseLong(row[3])));
            if (out.size() > MAX_ENTRIES) throw new IOException(Tr.t("more than 200 000 files"));
        }
    }

    /** Store clutter no game reads; the same list as the desktop's {@code COPY_SKIP}. */
    static final String[] COPY_SKIP = {"!_CommonRedist", "!__Installer", "!_Redist", "!Redist", "!DirectX",
            "!vcredist*", "!unins*.exe", "!unins*.dat", "!unins*.msg", "!Thumbs.db", "!desktop.ini", "!.DS_Store", "!*.log"};

    private static List<String> segs(String t) {
        List<String> out = new ArrayList<>();
        for (String x : t.toLowerCase(java.util.Locale.ROOT).split("[/\\\\]")) if (!x.isEmpty() && !x.equals(".")) out.add(x);
        return out;
    }

    private static boolean glob(String p, String t) {
        String[] parts = p.split("\\*", -1);
        if (parts.length == 1) return p.equals(t);
        if (!t.startsWith(parts[0])) return false;
        int at = parts[0].length();
        for (int i = 1; i < parts.length - 1; i++) {
            int f = t.indexOf(parts[i], at);
            if (f < 0) return false;
            at = f + parts[i].length();
        }
        return t.length() - at >= parts[parts.length - 1].length() && t.endsWith(parts[parts.length - 1]);
    }

    private static boolean segsMatch(List<String> p, int pi, List<String> s, int si) {
        if (pi == p.size()) return true;
        if (p.get(pi).equals("**")) {
            for (int i = si; i <= s.size(); i++) if (segsMatch(p, pi + 1, s, i)) return true;
            return false;
        }
        return si < s.size() && glob(p.get(pi), s.get(si)) && segsMatch(p, pi + 1, s, si + 1);
    }

    /** One {@code copy} line (without its {@code !}) against a relative path; as the desktop's {@code copy_match}. */
    static boolean copyMatch(String pattern, String rel) {
        List<String> p = segs(pattern), s = segs(rel);
        if (p.isEmpty() || s.isEmpty()) return false;
        if (pattern.startsWith("/")) return segsMatch(p, 0, s, 0);
        for (int i = 0; i < s.size(); i++) if (segsMatch(p, 0, s, i)) return true;
        return false;
    }

    /**
     * Whether the file at {@code rel} of a picked folder is sent: the descriptor's
     * {@code [[data]] copy} (docs/descriptors.md), as the desktop's {@code DataRequirement::copies}.
     */
    static boolean copies(JSONObject d, String rel) {
        if (d == null) return true;
        JSONArray files = d.optJSONArray("files"), known = d.optJSONArray("known"), copy = d.optJSONArray("copy");
        for (int i = 0; files != null && i < files.length(); i++) {
            String f = files.optString(i);
            if (!f.isEmpty() && copyMatch(f, rel)) return true;
        }
        for (int i = 0; known != null && i < known.length(); i++) {
            JSONObject k = known.optJSONObject(i);
            String f = k == null ? "" : k.optString("file");
            if (!f.isEmpty() && copyMatch(f, rel)) return true;
        }
        List<String> lines = new ArrayList<>(java.util.Arrays.asList(COPY_SKIP));
        boolean keep = true;
        for (int i = 0; copy != null && i < copy.length(); i++) {
            String l = copy.optString(i);
            lines.add(l);
            if (!l.startsWith("!")) keep = false;
        }
        for (String l : lines) {
            boolean ex = l.startsWith("!");
            if (copyMatch(ex ? l.substring(1) : l, rel)) keep = !ex;
        }
        return keep;
    }

    /**
     * A picked folder ({@code ACTION_OPEN_DOCUMENT_TREE}): zipped into the cache, as the desktop does,
     * only the files requirement {@code d} copies.
     */
    static Prepared prepareFolder(Context ctx, Uri tree, JSONObject d, Progress p) throws Exception {
        ContentResolver r = ctx.getContentResolver();
        String rootId = DocumentsContract.getTreeDocumentId(tree);
        String dir = "data";
        try (Cursor c = r.query(DocumentsContract.buildDocumentUriUsingTree(tree, rootId),
                new String[]{DocumentsContract.Document.COLUMN_DISPLAY_NAME}, null, null, null)) {
            if (c != null && c.moveToFirst()) dir = plainName(c.getString(0));
        }
        List<Entry> files = new ArrayList<>();
        list(r, tree, rootId, "", files);
        if (files.isEmpty()) throw new IOException(Tr.f("the folder {0} is empty", dir));
        int all = files.size();
        List<Entry> wanted = new ArrayList<>();
        for (Entry e : files) if (copies(d, e.rel)) wanted.add(e);
        if (wanted.isEmpty()) throw new IOException(Tr.f("none of the {0} files in {1} is one {2} needs", all, dir, d == null ? Tr.t("the game") : Game.text(d, "label")));
        return pack(ctx, dir, wanted, p);
    }

    // ------------------------------------------------ files this device already knows

    /** What requirement {@code d} names: its {@code files} and the {@code file} of its {@code known} entries. */
    private static List<String> named(JSONObject d) {
        List<String> out = new ArrayList<>();
        if (d == null) return out;
        JSONArray files = d.optJSONArray("files"), known = d.optJSONArray("known");
        for (int i = 0; files != null && i < files.length(); i++) if (!files.optString(i).isEmpty()) out.add(files.optString(i));
        for (int i = 0; known != null && i < known.length(); i++) {
            JSONObject k = known.optJSONObject(i);
            if (k != null && !k.optString("file").isEmpty()) out.add(k.optString("file"));
        }
        return out;
    }

    /** Whether {@code d} wants a folder (a named file below a folder, or {@code copy} lines), not one file. */
    static boolean wantsFolder(JSONObject d) {
        for (String f : named(d)) if (f.replace('\\', '/').replaceAll("^/+", "").contains("/")) return true;
        JSONArray copy = d == null ? null : d.optJSONArray("copy");
        return copy != null && copy.length() > 0;
    }

    /**
     * The folder (as a prefix of {@code rels}: "" or "Game Folder/") that holds what {@code d} names,
     * the shallowest one; "" when {@code d} names nothing; null when none of the paths has it.
     */
    static String rootOf(JSONObject d, List<String> rels) {
        List<String> want = named(d);
        if (want.isEmpty()) return rels.isEmpty() ? null : "";
        String best = null;
        for (String rel : rels) {
            List<String> s = segs(rel);
            for (int i = 0; i < s.size() && (best == null || i < segs(best).size()); i++) {
                String rest = String.join("/", s.subList(i, s.size()));
                boolean hit = false;
                for (String f : want) if (copyMatch("/" + f.replace('\\', '/').replaceAll("^/+", ""), rest)) hit = true;
                if (!hit) continue;
                // The prefix in the path's own spelling (segs lowercases).
                String[] orig = rel.split("/");
                StringBuilder b = new StringBuilder();
                for (int k = 0, n = 0; k < orig.length && n < i; k++) {
                    if (orig[k].isEmpty() || orig[k].equals(".")) continue;
                    b.append(orig[k]).append('/');
                    n++;
                }
                best = b.toString();
                break;
            }
        }
        return best;
    }

    /** This app's own files in Download/Warpzone/<game>/ (what an earlier transfer saved), paths relative to it. */
    static List<Entry> ownFiles(Context ctx, String game) {
        List<Entry> out = new ArrayList<>();
        String base = Transfer.shownDir(game) + "/";
        if (Build.VERSION.SDK_INT >= 29) {
            Uri all = android.provider.MediaStore.Downloads.EXTERNAL_CONTENT_URI;
            try (Cursor c = ctx.getContentResolver().query(all, new String[]{android.provider.MediaStore.MediaColumns._ID,
                            android.provider.MediaStore.MediaColumns.RELATIVE_PATH, android.provider.MediaStore.MediaColumns.DISPLAY_NAME,
                            android.provider.MediaStore.MediaColumns.SIZE},
                    android.provider.MediaStore.MediaColumns.RELATIVE_PATH + " LIKE ?", new String[]{base + "%"}, null)) {
                while (c != null && c.moveToNext()) {
                    String dir = c.getString(1), name = c.getString(2);
                    if (dir == null || name == null || !dir.toLowerCase(Locale.ROOT).startsWith(base.toLowerCase(Locale.ROOT))) continue;
                    String sub = dir.substring(base.length());
                    if (!sub.isEmpty() && !sub.endsWith("/")) sub += "/";
                    out.add(new Entry(android.content.ContentUris.withAppendedId(all, c.getLong(0)), sub + name, c.isNull(3) ? 0 : c.getLong(3)));
                    if (out.size() > MAX_ENTRIES) break;
                }
            } catch (Exception e) {
                return new ArrayList<>();
            }
        } else {
            walk(new File(Transfer.legacyRoot(ctx), Transfer.safe(game)), "", out);
        }
        Collections.sort(out, (a, b) -> a.rel.compareTo(b.rel));
        return out;
    }

    private static void walk(File dir, String rel, List<Entry> out) {
        File[] kids = dir.listFiles();
        if (kids == null) return;
        for (File k : kids) {
            String sub = rel.isEmpty() ? k.getName() : rel + "/" + k.getName();
            if (k.isDirectory()) walk(k, sub, out);
            else if (out.size() <= MAX_ENTRIES) out.add(new Entry(Uri.fromFile(k), sub, k.length()));
        }
    }

    /** The files under {@code root} that {@code d} copies, with paths relative to it. */
    private static List<Entry> under(List<Entry> all, String root, JSONObject d) {
        List<Entry> out = new ArrayList<>();
        for (Entry e : all) {
            if (!e.rel.startsWith(root)) continue;
            String rel = e.rel.substring(root.length());
            if (copies(d, rel)) out.add(new Entry(e.uri, rel, e.size));
        }
        return out;
    }

    private static String lastDir(String root, String fallback) {
        String r = root.endsWith("/") ? root.substring(0, root.length() - 1) : root;
        return r.isEmpty() ? plainName(fallback) : plainName(r.substring(r.lastIndexOf('/') + 1));
    }

    /**
     * The files of requirement {@code d} this device already has, without asking the player:
     * what an earlier transfer saved in Download/Warpzone/<game>/, else the folder picked for
     * the last send ({@code tree}, a kept grant). Null when neither has what {@code d} names.
     */
    static Prepared prepareKnown(Context ctx, String game, String gameName, JSONObject d, Uri tree, Progress p) throws Exception {
        List<Entry> own = ownFiles(ctx, game);
        List<String> rels = new ArrayList<>();
        for (Entry e : own) rels.add(e.rel);
        String root = rootOf(d, rels);
        if (root != null) {
            List<Entry> files = under(own, root, d);
            if (!files.isEmpty()) {
                Prepared pr = pack(ctx, lastDir(root, gameName), files, p);
                pr.from = Transfer.shownDir(game) + (root.isEmpty() ? "" : "/" + root.substring(0, root.length() - 1));
                return pr;
            }
        }
        // Kept as the one zip it came in (`android_zip`): it holds the folder already.
        if (d != null && d.optBoolean("android_zip", false)) {
            for (Entry e : own) {
                if (e.rel.contains("/") || !e.rel.toLowerCase(Locale.ROOT).endsWith(".zip")) continue;
                Prepared pr = prepareFile(ctx, e.uri, p);
                pr.kind = "zip";
                pr.from = Transfer.shownDir(game) + "/" + e.rel;
                return pr;
            }
        }
        Prepared shared = prepareShared(ctx, game, d, p);
        if (shared != null) return shared;
        if (tree == null) return null;
        ContentResolver r = ctx.getContentResolver();
        List<Entry> all = new ArrayList<>();
        String dir = "data";
        try {
            String rootId = DocumentsContract.getTreeDocumentId(tree);
            try (Cursor c = r.query(DocumentsContract.buildDocumentUriUsingTree(tree, rootId),
                    new String[]{DocumentsContract.Document.COLUMN_DISPLAY_NAME}, null, null, null)) {
                if (c != null && c.moveToFirst()) dir = plainName(c.getString(0));
            }
            list(r, tree, rootId, "", all);
        } catch (SecurityException | IOException | IllegalArgumentException e) {
            return null; // the grant is gone, or the folder
        }
        rels.clear();
        for (Entry e : all) rels.add(e.rel);
        root = rootOf(d, rels);
        if (root == null) return null;
        List<Entry> files = under(all, root, d);
        if (files.isEmpty()) return null;
        Prepared pr = pack(ctx, root.isEmpty() ? dir : lastDir(root, dir), files, p);
        pr.from = root.isEmpty() ? dir : dir + "/" + root.substring(0, root.length() - 1);
        return pr;
    }

    /** Whether this app may read shared storage itself (all files access, before Android 11 the read permission). */
    static boolean canReadShared(Context ctx) {
        if (Build.VERSION.SDK_INT >= 30) return android.os.Environment.isExternalStorageManager();
        return ctx.checkSelfPermission(android.Manifest.permission.READ_EXTERNAL_STORAGE) == android.content.pm.PackageManager.PERMISSION_GRANTED;
    }

    /** {@code rel} below {@code dir} with each name matched case-insensitively; null when it is not there. */
    private static File resolve(File dir, String rel) {
        File at = dir;
        for (String part : rel.replace('\\', '/').split("/")) {
            if (part.isEmpty() || part.equals(".")) continue;
            File exact = new File(at, part);
            if (exact.exists()) {
                at = exact;
                continue;
            }
            File[] kids = at.listFiles();
            File hit = null;
            for (int i = 0; kids != null && i < kids.length && hit == null; i++) if (kids[i].getName().equalsIgnoreCase(part)) hit = kids[i];
            if (hit == null) return null;
            at = hit;
        }
        return at;
    }

    private static boolean holds(File dir, List<String> want) {
        for (String f : want) {
            if (f.contains("*") || f.contains("?")) continue;
            File x = resolve(dir, f);
            if (x != null && x.isFile()) return true;
        }
        return false;
    }

    /** Breadth-first below {@code root}, at most {@code depth} levels, without Android/ and hidden folders. */
    private static File search(File root, List<String> want, int depth) {
        List<File> level = new ArrayList<>();
        level.add(root);
        int seen = 0;
        for (int d = 0; d <= depth && !level.isEmpty(); d++) {
            List<File> next = new ArrayList<>();
            for (File dir : level) {
                if (holds(dir, want)) return dir;
                File[] kids = dir.listFiles();
                if (kids == null) continue;
                java.util.Arrays.sort(kids);
                for (File k : kids) {
                    if (!k.isDirectory() || k.getName().startsWith(".")) continue;
                    if (d == 0 && k.getName().equalsIgnoreCase("Android")) continue;
                    if (++seen > 20_000) return null;
                    next.add(k);
                }
            }
            level = next;
        }
        return null;
    }

    /**
     * With {@link #canReadShared}: the folder on shared storage that holds what {@code d} names —
     * Download/Warpzone/<game> first, else the shallowest one within four levels (the game's own
     * folder, a copy the player made). Null without the permission or when there is none.
     */
    static Prepared prepareShared(Context ctx, String game, JSONObject d, Progress p) throws Exception {
        if (!canReadShared(ctx)) return null;
        File top = android.os.Environment.getExternalStorageDirectory();
        List<String> want = named(d);
        File mine = new File(top, Transfer.shownDir(game));
        File found;
        if (want.isEmpty()) {
            String[] k = mine.list();
            found = k != null && k.length > 0 ? mine : null;
        } else {
            found = mine.isDirectory() ? search(mine, want, 2) : null;
            if (found == null) found = search(top, want, 4);
        }
        if (found == null) return null;
        List<Entry> all = new ArrayList<>();
        walk(found, "", all);
        Collections.sort(all, (a, b) -> a.rel.compareTo(b.rel));
        List<Entry> files = under(all, "", d);
        if (files.isEmpty()) return null;
        Prepared pr = pack(ctx, plainName(found.getName()), files, p);
        String path = found.getAbsolutePath(), base = top.getAbsolutePath();
        pr.from = path.startsWith(base + "/") ? path.substring(base.length() + 1) : path;
        return pr;
    }

    /**
     * {@code files} as one zip under {@code dir}/, as the desktop sends a folder — made on the fly
     * (0.3.34): a first pass only counts and hashes it, every download writes it again, the same
     * bytes, so no copy of the game data needs space on the device.
     */
    private static Prepared pack(Context ctx, String dir, List<Entry> files, Progress p) throws Exception {
        long total = 0;
        for (Entry e : files) total += e.size;
        clearScratch(ctx);
        Prepared pr = new Prepared();
        pr.kind = "zip";
        pr.name = dir + ".zip";
        pr.dir = dir;
        pr.entries = files;
        final MessageDigest h = MessageDigest.getInstance("SHA-256");
        final long[] count = {0};
        OutputStream sink = new OutputStream() {
            @Override
            public void write(int b) {
                h.update((byte) b);
                count[0]++;
            }

            @Override
            public void write(byte[] b, int off, int len) {
                h.update(b, off, len);
                count[0] += len;
            }
        };
        writeZip(ctx, dir, files, sink, p, total);
        pr.sha256 = Util.hex(h.digest());
        pr.size = count[0];
        return pr;
    }

    /** The zip of {@code files}: stored entries with a fixed time, so every pass gives the same bytes. */
    static void writeZip(Context ctx, String dir, List<Entry> files, OutputStream to, Progress p, long total) throws IOException {
        ContentResolver r = ctx.getContentResolver();
        byte[] buf = new byte[1 << 16];
        long done = 0, shown = 0;
        ZipOutputStream z = new ZipOutputStream(new BufferedOutputStream(to, 1 << 16));
        // Game data rarely shrinks: no compression, only the zip's framing.
        z.setLevel(Deflater.NO_COMPRESSION);
        for (Entry e : files) {
            ZipEntry ze = new ZipEntry(dir + "/" + e.rel);
            ze.setTime(315532800000L); // 1980-01-01, the same in every pass
            z.putNextEntry(ze);
            try (InputStream in = r.openInputStream(e.uri)) {
                if (in == null) throw new IOException(Tr.f("cannot read {0}", e.rel));
                int n;
                while ((n = in.read(buf)) > 0) {
                    z.write(buf, 0, n);
                    done += n;
                    if (p != null && done - shown > (4 << 20)) {
                        shown = done;
                        p.at(Tr.f("Reading {0}…", dir), done, total);
                    }
                }
            }
            z.closeEntry();
        }
        z.finish();
        z.flush();
    }

    /** Remove zips an earlier, killed run left behind. */
    static void clearScratch(Context ctx) {
        File[] old = new File(ctx.getCacheDir(), "transfer").listFiles();
        if (old != null) for (File f : old) if (f.getName().startsWith("send-")) f.delete();
    }

    /** IPv4 addresses of this phone's networks (Wi-Fi, Ethernet, hotspot): where the other devices can reach it. */
    static List<String> addresses(int port) {
        List<String> out = new ArrayList<>();
        try {
            for (NetworkInterface ni : Collections.list(NetworkInterface.getNetworkInterfaces())) {
                if (!ni.isUp() || ni.isLoopback()) continue;
                String n = ni.getName() == null ? "" : ni.getName();
                // Mobile data and VPN tunnels do not lead to a device in the same room.
                boolean lan = n.startsWith("wlan") || n.startsWith("eth") || n.startsWith("ap") || n.startsWith("swlan") || n.startsWith("rndis") || n.startsWith("usb");
                for (InetAddress a : Collections.list(ni.getInetAddresses())) {
                    if (!(a instanceof Inet4Address) || a.isLoopbackAddress() || a.isLinkLocalAddress()) continue;
                    String s = a.getHostAddress() + ":" + port;
                    if (lan) out.add(0, s);
                    else if (a.isSiteLocalAddress()) out.add(s);
                }
            }
        } catch (Exception ignored) {
        }
        while (out.size() > 7) out.remove(out.size() - 1);
        out.add("127.0.0.1:" + port);
        return out;
    }

    // ---------------------------------------------------------------- serving

    final Context ctx;
    final Prepared file;
    final JSONObject offer;
    private final byte[] key = new byte[32];
    private final ServerSocket listener;
    final long started = System.currentTimeMillis();
    final AtomicLong sent = new AtomicLong();
    /** Bytes the latest receiver has got so far. */
    volatile long current;
    final AtomicInteger done = new AtomicInteger(), active = new AtomicInteger();
    volatile boolean stopped;
    volatile String error;
    private final Runnable changed;

    /**
     * Listen, offer `file` for `game`'s requirement `data` and serve it until
     * {@link #stop} or {@link #OFFER_FOR_MS}. Blocks for the first offer (call
     * it off the main thread); `changed` runs (on that thread) whenever the
     * status moves.
     */
    TransferSend(Context ctx, String game, String data, String label, Prepared file, Runnable changed) throws Exception {
        this.ctx = ctx.getApplicationContext();
        this.file = file;
        this.changed = changed;
        SecureRandom rnd = new SecureRandom();
        rnd.nextBytes(key);
        byte[] idb = new byte[16];
        rnd.nextBytes(idb);
        listener = new ServerSocket(0);
        int port = listener.getLocalPort();
        List<String> addrs = addresses(port);
        if (addrs.size() < 2) {
            listener.close();
            throw new IOException(Tr.t("this phone is on no Wi-Fi: the other device fetches the files over the local network"));
        }
        offer = new JSONObject()
                .put("id", Util.hex(idb))
                .put("game", game)
                .put("data", data)
                .put("label", label)
                .put("name", file.name)
                .put("kind", file.kind)
                .put("size", file.size)
                .put("sha256", file.sha256)
                .put("addrs", new JSONArray(addrs))
                .put("key", Util.hex(key))
                .put("device", deviceName(ctx));
        try {
            Api.offerTransfer(offer);
        } catch (Exception e) {
            listener.close();
            throw e;
        }
        Thread a = new Thread(this::acceptLoop, "wz-transfer-accept");
        a.setDaemon(true);
        a.start();
        Thread r = new Thread(this::renewLoop, "wz-transfer-offer");
        r.setDaemon(true);
        r.start();
    }

    /** Stop offering: the offer is withdrawn, a receiver being served is cut off, a packed zip deleted. */
    void stop() {
        if (stopped) return;
        stopped = true;
        try {
            listener.close();
        } catch (IOException ignored) {
        }
    }

    private void renewLoop() {
        long last = System.currentTimeMillis();
        String id = offer.optString("id");
        while (!stopped) {
            try {
                Thread.sleep(500);
            } catch (InterruptedException e) {
                break;
            }
            long now = System.currentTimeMillis();
            if (now - started > OFFER_FOR_MS && active.get() == 0) {
                stop();
                break;
            }
            if (now - last >= RENEW_MS) {
                last = now;
                String was = error;
                try {
                    Api.offerTransfer(offer);
                    error = null;
                } catch (Exception e) {
                    error = e.getMessage();
                }
                if (was == null ? error != null : !was.equals(error)) changed.run();
            }
        }
        try {
            Api.withdrawTransfer(id);
        } catch (Exception ignored) {
            // lapses on the server by itself within 5 minutes
        }
        // Give a receiver being cut off a moment, then drop the zip.
        for (int i = 0; i < 50 && active.get() > 0; i++) {
            try {
                Thread.sleep(100);
            } catch (InterruptedException e) {
                break;
            }
        }
        file.discard();
        changed.run();
    }

    private void acceptLoop() {
        while (!stopped) {
            final Socket s;
            try {
                s = listener.accept();
            } catch (IOException e) {
                if (!stopped) error = e.getMessage();
                break;
            }
            Thread t = new Thread(() -> {
                active.incrementAndGet();
                changed.run();
                boolean ok = false;
                try {
                    ok = serve(s);
                } catch (Exception ignored) {
                    // a receiver that went away or brought the wrong proof
                } finally {
                    try {
                        s.close();
                    } catch (IOException ignored) {
                    }
                    active.decrementAndGet();
                    if (ok) done.incrementAndGet();
                    changed.run();
                }
            }, "wz-transfer-send");
            t.setDaemon(true);
            t.start();
        }
        stop();
    }

    private static String line(InputStream in) throws IOException {
        StringBuilder b = new StringBuilder();
        for (int n = 0; n < 1024; n++) {
            int c = in.read();
            if (c < 0) throw new EOFException();
            if (c == '\n') break;
            if (c != '\r') b.append((char) c);
        }
        return b.toString();
    }

    /** One receiver: check the request and its proof, stream the file. True when all of it went out. */
    private boolean serve(Socket s) throws Exception {
        s.setSoTimeout(10000);
        InputStream in = new BufferedInputStream(s.getInputStream(), 4096);
        OutputStream out = new BufferedOutputStream(s.getOutputStream(), 1 << 16);
        String req = line(in);
        String want = Util.hex(proofOf(key));
        boolean proofOk = false;
        for (int i = 0; i < 32; i++) {
            String h = line(in);
            if (h.trim().isEmpty()) break;
            int colon = h.indexOf(':');
            if (colon > 0 && h.substring(0, colon).trim().equalsIgnoreCase("x-warpzone-proof"))
                proofOk = h.substring(colon + 1).trim().equalsIgnoreCase(want);
        }
        if (!req.startsWith("GET /t/" + offer.getString("id") + " ") || !proofOk) {
            out.write("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".getBytes(StandardCharsets.US_ASCII));
            out.flush();
            return false;
        }
        out.write("HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n".getBytes(StandardCharsets.US_ASCII));
        s.setSoTimeout(60000);
        byte[] aad = offer.getString("id").getBytes(StandardCharsets.UTF_8);
        Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
        SecretKeySpec k = new SecretKeySpec(key, "AES");
        byte[] buf = new byte[Transfer.CHUNK];
        long remaining = file.size, frame = 0;
        try (InputStream f = file.open(ctx)) {
            while (true) {
                if (stopped) return false;
                int n = (int) Math.min(remaining, Transfer.CHUNK);
                int got = 0;
                while (got < n) {
                    int r = f.read(buf, got, n - got);
                    if (r < 0) throw new IOException(Tr.t("the file got shorter"));
                    got += r;
                }
                remaining -= n;
                boolean last = remaining == 0;
                byte[] nonce = ByteBuffer.allocate(12).putLong(frame).put(new byte[]{0, 0, 0, (byte) (last ? 1 : 0)}).array();
                c.init(Cipher.ENCRYPT_MODE, k, new GCMParameterSpec(128, nonce));
                c.updateAAD(aad);
                byte[] ct = c.doFinal(buf, 0, n);
                out.write(ByteBuffer.allocate(4).putInt(ct.length).array());
                out.write(ct);
                sent.addAndGet(n);
                current = file.size - remaining;
                frame++;
                if (frame % 8 == 0) changed.run();
                if (last) break;
            }
        }
        out.flush();
        s.shutdownOutput();
        // Wait for the receiver to close, so the last bytes are not reset away.
        try {
            in.read();
        } catch (IOException ignored) {
        }
        return true;
    }

    private static byte[] proofOf(byte[] key) throws Exception {
        MessageDigest h = MessageDigest.getInstance("SHA-256");
        h.update("warpzone-transfer-v1".getBytes(StandardCharsets.US_ASCII));
        h.update(key);
        return h.digest();
    }
}
