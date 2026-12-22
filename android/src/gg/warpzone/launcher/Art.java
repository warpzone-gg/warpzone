package gg.warpzone.launcher;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.util.LruCache;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Library tiles: the server's launcher-only tile when the catalog names one
 * ("tile", its hash; GET /games/{id}/tile), else the best portrait grid of the
 * game on SteamGridDB (as the desktop launcher picks it,
 * crates/launcher/src/tileart.rs: public endpoints, no key; static, not
 * NSFW/humour/epilepsy), else the server's website art, else a
 * tile drawn from the game's accent colour (TileView). Images are kept in
 * the app's files (no-backup) directory, so the library also has its art
 * offline and Android does not throw it away to free space.
 *
 * Start-up: every tile first gets whatever picture is on the disk (a few
 * milliseconds, on threads of its own so it never waits behind the catalog's
 * network calls); a missing or week-old picture is fetched afterwards and
 * replaces it when it arrives. Every TileView that asks while a picture is
 * on its way gets it — the library is rebuilt several times during start-up,
 * and the tiles of a later build must not stay on the drawn placeholder.
 */
final class Art {
    private Art() {
    }

    interface Done {
        void art(Bitmap b);
    }

    private static final String[] IMAGE_HOSTS = {"https://cdn2.steamgriddb.com/", "https://cdn.steamgriddb.com/",
            "https://steamgriddb.com/"};
    private static final LruCache<String, Bitmap> mem = new LruCache<String, Bitmap>(24 * 1024 * 1024) {
        @Override
        protected int sizeOf(String k, Bitmap b) {
            return b.getByteCount();
        }
    };
    /** Tiles waiting for a key's picture, while it is being loaded or refreshed. */
    private static final Map<String, List<Done>> waiting = new HashMap<>();
    private static final ExecutorService disk = Executors.newFixedThreadPool(2);
    private static final ExecutorService net = Executors.newFixedThreadPool(3);
    private static final long WEEK = 7L * 86400000L;

    /** The server's tile hash, "" when the game has none. */
    private static String tile(Game g) {
        String t = g.d.optString("tile", "");
        return t.matches("[0-9a-zA-Z]{1,64}") ? t : "";
    }

    /**
     * Where the picked image comes from: the SteamGridDB id, else the
     * descriptor's art. Part of the cache file name and the memory key, so a
     * changed id or art URL is picked again at once. Never contains '-'.
     */
    private static String source(Game g) {
        long sgdb = g.steamGridDb();
        if (sgdb > 0) return "sgdb" + sgdb;
        return "art" + Integer.toHexString(g.d.optString("art", "").hashCode());
    }

    /** Memory cache key: a new server tile, SteamGridDB id or art URL is a new entry. */
    private static String key(Game g) {
        return g.id + "#" + tile(g) + "#" + source(g);
    }

    static Bitmap cached(Game g) {
        return mem.get(key(g));
    }

    /**
     * The game's picture for `done` (on the main thread): at once from the
     * disk when there is one, again when a fresher one arrives. Nothing when
     * the memory cache has it and nothing is on its way.
     */
    static void load(final Game g, final Done done) {
        final String key = key(g);
        synchronized (waiting) {
            List<Done> l = waiting.get(key);
            if (l != null) {
                l.add(done);
                return;
            }
            if (mem.get(key) != null) return;
            l = new ArrayList<>();
            l.add(done);
            waiting.put(key, l);
        }
        disk.execute(() -> {
            Local local = null;
            try {
                local = fromDisk(g);
            } catch (RuntimeException e) {
                WzApp.reportBug("tile art", e);
            }
            final boolean fresh = local != null && local.fresh;
            deliver(key, local != null ? local.bitmap : null, !fresh);
            if (fresh) return;
            net.execute(() -> {
                Bitmap b = null;
                try {
                    b = fromNetwork(g);
                } catch (Exception e) {
                    if (e instanceof RuntimeException) WzApp.reportBug("tile art", e);
                }
                deliver(key, b, false);
            });
        });
    }

    /** Hand a picture (if any) to the waiting tiles; `more`: keep them waiting for a fresher one. */
    private static void deliver(String key, Bitmap b, boolean more) {
        final List<Done> to;
        synchronized (waiting) {
            if (b != null) mem.put(key, b);
            List<Done> l = more ? waiting.get(key) : waiting.remove(key);
            to = l == null ? new ArrayList<>() : new ArrayList<>(l);
        }
        if (b == null || to.isEmpty()) return;
        WzApp.runOnMain(() -> {
            for (Done d : to) d.art(b);
        });
    }

    /** What the disk has for a game; `fresh`: no network needed. */
    private static final class Local {
        final Bitmap bitmap;
        final boolean fresh;

        Local(Bitmap b, boolean f) {
            bitmap = b;
            fresh = f;
        }
    }

    private static Local fromDisk(Game g) {
        String t = tile(g);
        if (!t.isEmpty()) {
            File f = new File(dir(), g.id + "-" + t + ".tile");
            Bitmap b = f.exists() ? decode(f) : null;
            if (b != null) return new Local(b, true);
        }
        File f = new File(dir(), g.id + "-" + source(g) + ".img");
        if (f.exists()) {
            Bitmap b = decode(f);
            if (b != null) return new Local(b, t.isEmpty() && System.currentTimeMillis() - f.lastModified() < WEEK);
        }
        // A new source, or a server tile not fetched yet: the previous picture meanwhile.
        for (File o : otherImages(g, f)) {
            Bitmap b = decode(o);
            if (b != null) return new Local(b, false);
        }
        return null;
    }

    /** The server's tile, else the picked picture, fetched anew; null when that fails (offline). */
    private static Bitmap fromNetwork(Game g) {
        Bitmap own = serverTile(g);
        if (own != null) return own;
        File f = new File(dir(), g.id + "-" + source(g) + ".img");
        String url = pick(g);
        if (url != null && save(url, f)) {
            Bitmap n = decode(f);
            if (n != null) {
                // The source changed (a new SteamGridDB id or art URL): the old picture goes.
                for (File o : otherImages(g, f)) o.delete();
                return n;
            }
        }
        // Offline or no luck: keep the old choice another week rather than ask on every start.
        if (f.exists()) f.setLastModified(System.currentTimeMillis());
        return null;
    }

    private static File dirMade;

    /** files/art (no backup), with what 0.3.10 and older kept in cache/art moved over once. */
    private static synchronized File dir() {
        if (dirMade != null) return dirMade;
        File d = new File(WzApp.app.getNoBackupFilesDir(), "art");
        d.mkdirs();
        File old = new File(WzApp.app.getCacheDir(), "art");
        File[] fs = old.listFiles();
        for (int i = 0; fs != null && i < fs.length; i++) {
            File to = new File(d, fs[i].getName());
            if (fs[i].getName().endsWith(".part") || to.exists() || !fs[i].renameTo(to)) fs[i].delete();
        }
        old.delete();
        dirMade = d;
        return d;
    }

    private static Bitmap decode(File f) {
        BitmapFactory.Options o = new BitmapFactory.Options();
        o.inJustDecodeBounds = true;
        BitmapFactory.decodeFile(f.getPath(), o);
        int sample = 1;
        while (o.outWidth / (sample * 2) >= 300) sample *= 2;
        o = new BitmapFactory.Options();
        o.inSampleSize = sample;
        return BitmapFactory.decodeFile(f.getPath(), o);
    }

    /** The server's tile, cached as <id>-<hash>.tile (older ones removed). */
    private static Bitmap serverTile(Game g) {
        String t = tile(g);
        if (t.isEmpty()) return null;
        File f = new File(dir(), g.id + "-" + t + ".tile");
        if (f.exists()) {
            Bitmap b = decode(f);
            if (b != null) return b;
        }
        if (!save(Api.api("/games/" + Api.q(g.id) + "/tile"), f)) return null;
        File[] old = dir().listFiles();
        for (int i = 0; old != null && i < old.length; i++) {
            String n = old[i].getName();
            if (n.startsWith(g.id + "-") && n.endsWith(".tile") && !n.equals(f.getName())
                    && n.indexOf('-', g.id.length() + 1) < 0) old[i].delete();
        }
        return decode(f);
    }

    /** This game's picked-image files (<id>.img from 0.3.7 and older, <id>-<source>.img) other than keep. */
    private static File[] otherImages(Game g, File keep) {
        java.util.List<File> r = new java.util.ArrayList<>();
        File[] all = dir().listFiles();
        for (int i = 0; all != null && i < all.length; i++) {
            String n = all[i].getName();
            if (n.equals(keep.getName())) continue;
            boolean legacy = n.equals(g.id + ".img");
            boolean keyed = n.startsWith(g.id + "-") && n.endsWith(".img") && n.indexOf('-', g.id.length() + 1) < 0;
            if (legacy || keyed) r.add(all[i]);
        }
        return r.toArray(new File[0]);
    }

    private static String pick(Game g) {
        long sgdb = g.steamGridDb();
        if (sgdb > 0) {
            try {
                JSONObject body = new JSONObject();
                body.put("asset_type", "grid");
                body.put("game_id", new JSONArray().put(sgdb));
                body.put("order", "score_desc");
                body.put("page", 0);
                body.put("dimensions", new JSONArray().put("600x900").put("342x482").put("660x930"));
                JSONObject a = (JSONObject) Api.post("https://www.steamgriddb.com/api/public/search/assets", body);
                JSONObject data = a.optJSONObject("data");
                JSONArray assets = data != null ? data.optJSONArray("assets") : null;
                for (int i = 0; assets != null && i < assets.length(); i++) {
                    JSONObject x = assets.getJSONObject(i);
                    boolean ok = !x.optBoolean("nsfw") && !x.optBoolean("humor") && !x.optBoolean("epilepsy")
                            && !x.optBoolean("is_animated") && x.optInt("height") > x.optInt("width")
                            && !x.optString("mime").contains("gif");
                    if (ok) return x.optString("url");
                }
            } catch (Exception e) {
                // Offline or the public endpoint changed: the server's art or the drawn tile.
            }
        }
        String art = g.d.optString("art", "");
        if (art.isEmpty() || art.equals("null")) return WzApp.server() + "/art/" + g.id + ".jpg";
        return art.startsWith("http") ? art : WzApp.server() + (art.startsWith("/") ? art : "/static/" + art);
    }

    private static boolean save(String url, File f) {
        boolean ours = url.startsWith(WzApp.server() + "/");
        boolean sgdb = false;
        for (String h : IMAGE_HOSTS) sgdb |= url.startsWith(h);
        if (!ours && !sgdb) return false;
        try {
            HttpURLConnection c = Api.open(url);
            if (c.getResponseCode() != 200) {
                c.disconnect();
                return false;
            }
            File part = new File(f.getPath() + ".part");
            try (InputStream in = c.getInputStream(); FileOutputStream out = new FileOutputStream(part)) {
                byte[] buf = new byte[65536];
                int n;
                long total = 0;
                while ((n = in.read(buf)) > 0) {
                    total += n;
                    if (total > 16L * 1024 * 1024) throw new java.io.IOException("image too large");
                    out.write(buf, 0, n);
                }
            } finally {
                c.disconnect();
            }
            return part.renameTo(f);
        } catch (Exception e) {
            return false;
        }
    }
}
