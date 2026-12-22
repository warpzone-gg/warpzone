package gg.warpzone.launcher;

import org.json.JSONObject;

import java.io.File;
import java.io.FileOutputStream;
import java.net.HttpURLConnection;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Map;

/**
 * The library's sort key: a game's title on SteamGridDB (as the desktop
 * launcher has it, crates/core/src/griddb.rs `Cache::game_name`), else its
 * own name. Titles are kept a month in files/griddb (no backup), so the order
 * is there offline and at start-up; refresh() runs off the main thread.
 */
final class Titles {
    private Titles() {
    }

    private static final long MONTH = 30L * 86400000L;
    /** id → {at, name} as on the disk; read once per id. */
    private static final Map<Long, JSONObject> mem = new HashMap<>();

    private static File file(long id) {
        File d = new File(WzApp.app.getNoBackupFilesDir(), "griddb");
        d.mkdirs();
        return new File(d, "game-" + id + ".json");
    }

    private static synchronized JSONObject entry(long id) {
        if (mem.containsKey(id)) return mem.get(id);
        JSONObject e = null;
        try {
            File f = file(id);
            if (f.exists()) e = new JSONObject(new String(Util.readAll(f), StandardCharsets.UTF_8));
        } catch (Exception ignored) {
        }
        mem.put(id, e);
        return e;
    }

    /** The name the library is sorted by: SteamGridDB's title, else the game's. */
    static String sortName(Game g) {
        long id = g.steamGridDb();
        JSONObject e = id > 0 ? entry(id) : null;
        String n = e != null ? e.optString("name", "").trim() : "";
        return n.isEmpty() ? g.name : n;
    }

    /** Fetches the title when it is missing or a month old (network: not on the main thread). */
    static void refresh(long id) {
        if (id <= 0) return;
        JSONObject e = entry(id);
        if (e != null && System.currentTimeMillis() - e.optLong("at") < MONTH) return;
        try {
            // The public endpoint answers only requests from its own site.
            HttpURLConnection c = Api.open("https://www.steamgriddb.com/api/public/game/" + id);
            c.setRequestProperty("Accept", "application/json");
            c.setRequestProperty("Referer", "https://www.steamgriddb.com/game/" + id);
            String body;
            try {
                if (c.getResponseCode() != 200) return;
                body = new String(Util.readAll(c.getInputStream()), StandardCharsets.UTF_8);
            } finally {
                c.disconnect();
            }
            JSONObject data = new JSONObject(body).optJSONObject("data");
            JSONObject game = data != null ? data.optJSONObject("game") : null;
            String name = game != null ? game.optString("name", "").trim() : "";
            if (name.isEmpty()) return;
            JSONObject n = new JSONObject().put("at", System.currentTimeMillis()).put("name", name);
            File f = file(id), part = new File(f.getPath() + ".part");
            try (FileOutputStream out = new FileOutputStream(part)) {
                out.write(n.toString().getBytes(StandardCharsets.UTF_8));
            }
            if (part.renameTo(f)) synchronized (Titles.class) {
                mem.put(id, n);
            }
        } catch (Exception ignored) {
            // Offline or the endpoint changed: the stale title or the game's own name.
        }
    }
}
