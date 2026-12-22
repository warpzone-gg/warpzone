package gg.warpzone.launcher;

import android.content.ContentResolver;
import android.content.ContentValues;
import android.content.Context;
import android.net.Uri;
import android.os.Build;
import android.os.Environment;
import android.provider.MediaStore;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.BufferedInputStream;
import java.io.DataInputStream;
import java.io.EOFException;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Enumeration;
import java.util.List;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

import javax.crypto.Cipher;
import javax.crypto.spec.GCMParameterSpec;
import javax.crypto.spec.SecretKeySpec;

/**
 * Game files from another of the player's devices (the desktop launcher's
 * "Send to my other devices", or `wz send-data`): the same wire as
 * warpzone_core::transfer (crates/core/src/transfer.rs) — an HTTP-shaped
 * request with a proof of the offer's key, then AES-256-GCM frames straight
 * from the other device over the local network. What arrives is saved in
 * Download/Warpzone/<game>/ (a folder unpacked), where the game's own file
 * picker finds it.
 */
final class Transfer {
    private Transfer() {
    }

    static final int CHUNK = 256 * 1024;

    interface Progress {
        void at(long done, long total);
    }

    /** Where received files of `game` are, as the player sees the path. */
    static String shownDir(String game) {
        return Environment.DIRECTORY_DOWNLOADS + "/Warpzone/" + safe(game);
    }

    static String safe(String s) {
        StringBuilder b = new StringBuilder();
        for (char ch : s.toCharArray()) b.append(Character.isLetterOrDigit(ch) || "-_. ".indexOf(ch) >= 0 ? ch : '_');
        String r = b.toString().trim();
        while (r.startsWith(".")) r = r.substring(1);
        return r.isEmpty() ? "data" : r;
    }

    private static byte[] proof(byte[] key) throws Exception {
        MessageDigest h = MessageDigest.getInstance("SHA-256");
        h.update("warpzone-transfer-v1".getBytes(StandardCharsets.US_ASCII));
        h.update(key);
        return h.digest();
    }

    private static String line(InputStream in) throws IOException {
        StringBuilder b = new StringBuilder();
        for (int n = 0; n < 4096; n++) {
            int c = in.read();
            if (c < 0) throw new EOFException("the other device hung up");
            if (c == '\n') break;
            if (c != '\r') b.append((char) c);
        }
        return b.toString();
    }

    /** Connect to the first address that answers and asks nothing more; the stream at the first frame. */
    private static Socket connect(JSONObject offer, byte[] key, InputStream[] in) throws Exception {
        JSONArray addrs = offer.optJSONArray("addrs");
        String req = "GET /t/" + offer.getString("id") + " HTTP/1.1\r\nHost: warpzone\r\nX-Warpzone-Proof: "
                + Util.hex(proof(key)) + "\r\nConnection: close\r\n\r\n";
        Exception last = null;
        for (int i = 0; addrs != null && i < addrs.length(); i++) {
            String a = addrs.optString(i);
            int colon = a.lastIndexOf(':');
            if (colon <= 0) continue;
            String host = a.substring(0, colon).replace("[", "").replace("]", "");
            if (host.equals("127.0.0.1") || host.equals("::1")) continue; // that would be this phone
            Socket s = new Socket();
            try {
                s.connect(new InetSocketAddress(host, Integer.parseInt(a.substring(colon + 1))), 3000);
                s.setSoTimeout(30000);
                s.getOutputStream().write(req.getBytes(StandardCharsets.US_ASCII));
                InputStream is = new BufferedInputStream(s.getInputStream(), 1 << 16);
                String status = line(is);
                if (!status.startsWith("HTTP/1.1 200") && !status.startsWith("HTTP/1.0 200"))
                    throw new IOException("the other device said: " + status);
                while (!line(is).isEmpty()) {
                    // headers
                }
                in[0] = is;
                return s;
            } catch (Exception e) {
                last = e;
                try {
                    s.close();
                } catch (IOException ignored) {
                }
            }
        }
        String dev = offer.optString("device", "");
        throw new IOException(Tr.f("Could not reach {0}: both devices need to be on the same network", dev.isEmpty() ? Tr.t("the other device") : dev)
                + (last != null ? " (" + last.getMessage() + ")" : ""));
    }

    /**
     * Fetch the offer and save it; returns where it is, as the player sees it.
     * A folder arrives unpacked, or as the one zip it came in when `asZip`
     * (the descriptor's `[[data]] android_zip`: games that import a zip the
     * player taps in Files or shares to them).
     */
    static String receive(Context ctx, String game, JSONObject offer, boolean asZip, Progress p) throws Exception {
        byte[] key = Util.unhex(offer.getString("key"));
        if (key == null || key.length != 32) throw new IOException("bad transfer key");
        byte[] aad = offer.getString("id").getBytes(StandardCharsets.UTF_8);
        long size = offer.getLong("size");
        File dir = new File(ctx.getCacheDir(), "transfer");
        dir.mkdirs();
        File part = new File(dir, "receiving");
        InputStream[] ins = new InputStream[1];
        Socket sock = connect(offer, key, ins);
        try {
            DataInputStream in = new DataInputStream(ins[0]);
            MessageDigest h = MessageDigest.getInstance("SHA-256");
            Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
            SecretKeySpec k = new SecretKeySpec(key, "AES");
            long got = 0, frame = 0;
            byte[] buf = new byte[CHUNK + 16];
            try (OutputStream out = new FileOutputStream(part)) {
                while (true) {
                    int len;
                    try {
                        len = in.readInt();
                        if (len < 16 || len > CHUNK + 16) throw new IOException(Tr.t("the other device sent garbage"));
                        in.readFully(buf, 0, len);
                    } catch (EOFException e) {
                        throw new IOException(Tr.t("the transfer broke off: try again"));
                    }
                    boolean last = got + (len - 16) >= size;
                    byte[] nonce = ByteBuffer.allocate(12).putLong(frame).put(new byte[]{0, 0, 0, (byte) (last ? 1 : 0)}).array();
                    c.init(Cipher.DECRYPT_MODE, k, new GCMParameterSpec(128, nonce));
                    c.updateAAD(aad);
                    byte[] pt;
                    try {
                        pt = c.doFinal(buf, 0, len);
                    } catch (javax.crypto.AEADBadTagException e) {
                        throw new IOException(Tr.t("the files arrived damaged: try again"));
                    }
                    h.update(pt);
                    out.write(pt);
                    got += pt.length;
                    frame++;
                    p.at(got, size);
                    if (last) break;
                }
            }
            if (!Util.hex(h.digest()).equalsIgnoreCase(offer.getString("sha256")))
                throw new IOException(Tr.t("the files arrived damaged (checksum differs): try again"));
        } catch (Exception e) {
            part.delete();
            throw e;
        } finally {
            sock.close();
        }
        try {
            clear(ctx, game);
            String name = safe(offer.getString("name"));
            boolean zip = "zip".equals(offer.optString("kind"));
            record(ctx, game, offer.optString("data"), zip ? entries(part) : java.util.Collections.singletonList(name));
            if (zip && asZip) {
                if (!name.toLowerCase(java.util.Locale.ROOT).endsWith(".zip")) name += ".zip";
                try (InputStream is = new FileInputStream(part)) {
                    save(ctx, game, "", name, "application/zip", is);
                }
                return shownDir(game) + "/" + name;
            }
            if (zip) {
                try (ZipFile z = new ZipFile(part)) {
                    Enumeration<? extends ZipEntry> es = z.entries();
                    while (es.hasMoreElements()) {
                        ZipEntry e = es.nextElement();
                        if (e.isDirectory()) continue;
                        String rel = e.getName().replace('\\', '/');
                        if (rel.startsWith("/") || ("/" + rel + "/").contains("/../")) throw new IOException("unsafe path in the files");
                        int slash = rel.lastIndexOf('/');
                        try (InputStream is = z.getInputStream(e)) {
                            save(ctx, game, slash < 0 ? "" : rel.substring(0, slash), rel.substring(slash + 1), "application/octet-stream", is);
                        }
                    }
                }
                String folder = name.endsWith(".zip") ? name.substring(0, name.length() - 4) : name;
                return shownDir(game) + "/" + folder;
            }
            try (InputStream is = new FileInputStream(part)) {
                save(ctx, game, "", name, "application/octet-stream", is);
            }
            return shownDir(game) + "/" + name;
        } finally {
            part.delete();
        }
    }

    // ------------------------------------------------ what arrived, against what the game copies

    private static File recordOf(Context ctx, String game, String data) {
        return new File(new File(new File(ctx.getFilesDir(), "received"), safe(game)), safe(data) + ".txt");
    }

    /** Note the paths that arrived for `data` (one per line), for {@link #missing}. */
    private static void record(Context ctx, String game, String data, List<String> rels) {
        File f = recordOf(ctx, game, data);
        f.getParentFile().mkdirs();
        try (OutputStream o = new FileOutputStream(f)) {
            o.write(String.join("\n", rels).getBytes(StandardCharsets.UTF_8));
        } catch (IOException ignored) {
            // without it, missing() looks at the files themselves
        }
    }

    private static List<String> entries(File zip) throws IOException {
        List<String> out = new ArrayList<>();
        try (ZipFile z = new ZipFile(zip)) {
            entriesOf(z, out);
        }
        return out;
    }

    private static void entriesOf(ZipFile z, List<String> out) {
        Enumeration<? extends ZipEntry> es = z.entries();
        while (es.hasMoreElements()) {
            ZipEntry e = es.nextElement();
            if (!e.isDirectory()) out.add(e.getName().replace('\\', '/'));
        }
    }

    /**
     * The {@code copy} lines of requirement {@code d} that nothing received for it matches
     * (2026-12-13: a game's copy list grew after its files were sent here, and the game missed
     * the new ones): empty when all are there, null when this cannot tell (nothing received, or
     * nothing left of it). What arrived is what {@link #record} noted, else (received before
     * 0.3.74) this app's own files in Download/Warpzone/<game>/, a zip there read inside.
     */
    static List<String> missing(Context ctx, String game, JSONObject d) {
        JSONArray copy = d.optJSONArray("copy");
        List<String> lines = new ArrayList<>();
        for (int i = 0; copy != null && i < copy.length(); i++) {
            String l = copy.optString(i);
            if (!l.isEmpty() && !l.startsWith("!")) lines.add(l);
        }
        List<String> rels = new ArrayList<>();
        File rec = recordOf(ctx, game, d.optString("id"));
        if (rec.isFile()) {
            try (InputStream in = new FileInputStream(rec)) {
                for (String l : new String(Util.readAll(in), StandardCharsets.UTF_8).split("\n")) if (!l.isEmpty()) rels.add(l);
            } catch (IOException ignored) {
            }
        } else {
            for (TransferSend.Entry e : TransferSend.ownFiles(ctx, game)) {
                if (!e.rel.toLowerCase(java.util.Locale.ROOT).endsWith(".zip")) {
                    rels.add(e.rel);
                    continue;
                }
                try (android.os.ParcelFileDescriptor fd = ctx.getContentResolver().openFileDescriptor(e.uri, "r");
                     ZipFile z = new ZipFile("/proc/self/fd/" + fd.getFd())) {
                    entriesOf(z, rels);
                } catch (Exception ignored) {
                    rels.add(e.rel);
                }
            }
        }
        if (rels.isEmpty()) return null;
        String root = TransferSend.rootOf(d, rels);
        if (root == null) return null;
        List<String> out = new ArrayList<>();
        for (String l : lines) {
            boolean hit = false;
            for (String r : rels) {
                if (r.startsWith(root) && TransferSend.copyMatch(l, r.substring(root.length()))) {
                    hit = true;
                    break;
                }
            }
            if (!hit) out.add(l);
        }
        return out;
    }

    /** Remove what an earlier transfer saved for `game` (only this app's own files). */
    private static void clear(Context ctx, String game) {
        if (Build.VERSION.SDK_INT >= 29) {
            try {
                ctx.getContentResolver().delete(MediaStore.Downloads.EXTERNAL_CONTENT_URI,
                        MediaStore.MediaColumns.RELATIVE_PATH + " LIKE ?", new String[]{shownDir(game) + "/%"});
            } catch (Exception ignored) {
                // nothing there, or not ours
            }
        } else {
            rm(new File(legacyRoot(ctx), safe(game)));
        }
    }

    private static void rm(File f) {
        File[] kids = f.listFiles();
        if (kids != null) for (File k : kids) rm(k);
        f.delete();
    }

    static File legacyRoot(Context ctx) {
        return new File(ctx.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS), "Warpzone");
    }

    private static void save(Context ctx, String game, String sub, String name, String mime, InputStream in) throws IOException {
        byte[] buf = new byte[1 << 16];
        if (Build.VERSION.SDK_INT >= 29) {
            ContentResolver r = ctx.getContentResolver();
            ContentValues v = new ContentValues();
            v.put(MediaStore.MediaColumns.DISPLAY_NAME, name);
            v.put(MediaStore.MediaColumns.MIME_TYPE, mime);
            v.put(MediaStore.MediaColumns.RELATIVE_PATH, shownDir(game) + (sub.isEmpty() ? "" : "/" + sub));
            v.put(MediaStore.MediaColumns.IS_PENDING, 1);
            Uri u = r.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
            if (u == null) throw new IOException("could not save " + name + " in Downloads");
            try (OutputStream out = r.openOutputStream(u)) {
                if (out == null) throw new IOException("could not write " + name);
                int n;
                while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
            } catch (IOException e) {
                r.delete(u, null, null);
                throw e;
            }
            v.clear();
            v.put(MediaStore.MediaColumns.IS_PENDING, 0);
            r.update(u, v, null, null);
            return;
        }
        File d = new File(new File(legacyRoot(ctx), safe(game)), sub);
        if (!d.isDirectory() && !d.mkdirs()) throw new IOException("could not make " + d);
        try (OutputStream out = new FileOutputStream(new File(d, name))) {
            int n;
            while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
        }
    }
}
