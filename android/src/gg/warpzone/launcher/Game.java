package gg.warpzone.launcher;

import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.graphics.Color;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.List;

/** A game descriptor (docs/descriptors.md) plus what this device knows about it. */
final class Game {
    final JSONObject d;
    final String id, name;
    /** Package of the game's APK (`launch.exec.android`); may be learnt from the downloaded APK. */
    String pkg;
    JSONObject release;
    /** Set while a download or install runs: what the button shows instead. */
    String busy;
    int progress = -1;

    Game(JSONObject d) {
        this.d = d;
        id = d.optString("id");
        // "Some Game (some-game-port)" is "Some Game": the project id says nothing to players.
        String n = d.optString("name", id), suffix = " (" + id + ")";
        name = n.endsWith(suffix) && n.length() > suffix.length() ? n.substring(0, n.length() - suffix.length()).trim() : n;
        JSONObject exec = launch().optJSONObject("exec");
        pkg = exec != null ? exec.optString("android", null) : null;
        if (pkg == null || pkg.isEmpty()) pkg = WzApp.app.prefs.getString("pkg." + id, null);
    }

    /** Only games with an Android build show up on Android. */
    static boolean onAndroid(JSONObject d) {
        JSONObject inst = d.optJSONObject("install");
        JSONObject assets = inst != null ? inst.optJSONObject("assets") : null;
        return !d.optBoolean("hidden") && assets != null && assets.has("android");
    }

    JSONObject launch() {
        JSONObject l = d.optJSONObject("launch");
        return l != null ? l : new JSONObject();
    }

    /** A descriptor's text. A key it does not set arrives as JSON null, which optString turns into "null". */
    String text(String key) {
        return d.isNull(key) ? "" : d.optString(key, "");
    }

    /**
     * A descriptor text in the language shown now: the server sends the English
     * text as `key` and every language as `key_i18n` (docs/descriptors.md#languages).
     * Works on any object of the descriptor (a [[data]] entry, a ladder queue).
     */
    static String text(JSONObject o, String key) {
        if (o == null || o.isNull(key) && !o.has(key + "_i18n")) return "";
        String plain = o.optString(key, "");
        JSONObject m = o.optJSONObject(key + "_i18n");
        if (m == null) return plain;
        String lang = Tr.language();
        String t = m.optString(lang, "");
        if (!t.isEmpty()) return t;
        // Its language (`de` for `de-AT`); Chinese scripts do not stand in for each other.
        String base = lang.split("-")[0];
        if (!base.equals("zh")) {
            for (java.util.Iterator<String> it = m.keys(); it.hasNext(); ) {
                String k = it.next();
                if (k.split("-")[0].equalsIgnoreCase(base) && !m.optString(k, "").isEmpty()) return m.optString(k);
            }
        }
        return m.optString("en", plain);
    }

    String localText(String key) {
        return text(d, key);
    }

    String tagline() {
        return text(d, "tagline");
    }

    int accent() {
        try {
            return Color.parseColor(d.optString("accent", "#7c5cff"));
        } catch (Exception e) {
            return 0xff7c5cff;
        }
    }

    int localPlayers() {
        return d.optInt("local_players", 1);
    }

    int onlinePlayers() {
        JSONObject r = d.optJSONObject("rooms");
        return r != null ? r.optInt("max_players", 0) : 0;
    }

    long steamGridDb() {
        return d.optLong("steamgriddb", 0);
    }

    boolean canHost() {
        JSONArray h = launch().optJSONArray("host");
        return h != null && h.length() > 0 && d.optInt("tier") >= 2;
    }

    JSONObject asset() {
        JSONObject a = release != null ? release.optJSONObject("assets") : null;
        return a != null ? a.optJSONObject("android") : null;
    }

    String latestVersion() {
        return release != null ? release.optString("version", null) : null;
    }

    PackageInfo installed() {
        if (pkg == null) return null;
        try {
            return WzApp.app.getPackageManager().getPackageInfo(pkg, 0);
        } catch (PackageManager.NameNotFoundException e) {
            return null;
        }
    }

    String installedVersion() {
        PackageInfo p = installed();
        return p != null ? p.versionName : null;
    }

    /**
     * Whether a Warpzone launcher installed the game: this one, or one under
     * another application id (every one takes `gg.warpzone.launcher.WARP`).
     * A copy from GitHub, a store or adb belongs to whoever installed it, and
     * automatic updates pass it over (0.3.97); "Update" on its page still works.
     */
    boolean ours() {
        if (pkg == null) return false;
        PackageManager pm = WzApp.app.getPackageManager();
        String by;
        try {
            by = android.os.Build.VERSION.SDK_INT >= 30 ? pm.getInstallSourceInfo(pkg).getInstallingPackageName()
                    : pm.getInstallerPackageName(pkg);
        } catch (Exception e) {
            return false;
        }
        if (by == null) return false;
        if (by.equals(WzApp.app.getPackageName())) return true;
        return !pm.queryIntentActivities(new Intent("gg.warpzone.launcher.WARP").setPackage(by), 0).isEmpty();
    }

    /** The package `launch.exec.android` names, or null. */
    String declaredPkg() {
        JSONObject exec = launch().optJSONObject("exec");
        String p = exec != null ? exec.optString("android", "") : "";
        return p.isEmpty() ? null : p;
    }

    /**
     * An app the game had before its current package (`launch.android_earlier`)
     * that is still on this device, with its own data: the page says so.
     */
    String earlierInstalled() {
        JSONArray a = launch().optJSONArray("android_earlier");
        for (int i = 0; a != null && i < a.length(); i++) {
            String p = a.optString(i, "");
            if (p.isEmpty() || p.equals(pkg)) continue;
            try {
                WzApp.app.getPackageManager().getPackageInfo(p, 0);
                return p;
            } catch (PackageManager.NameNotFoundException e) {
                // not here
            }
        }
        return null;
    }

    boolean updateAvailable() {
        String have = installedVersion(), latest = latestVersion();
        return have != null && asset() != null && Util.newer(latest, have);
    }

    /** The game's own start intent with the launcher's arguments (`warpzone.args`, see crates/core/src/launch.rs). */
    Intent startIntent(List<String> args) {
        if (pkg == null) return null;
        Intent i = WzApp.app.getPackageManager().getLaunchIntentForPackage(pkg);
        if (i == null) return null;
        i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        if (args != null && !args.isEmpty()) {
            i.putExtra("warpzone.args", args.toArray(new String[0]));
            // A running game gets the new intent instead of being restarted.
            i.addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP);
        }
        i.putExtra("warpzone.launched", true);
        i.putExtra("warpzone.server", WzApp.server());
        // Settings for all games, the desktop's settings.json (2026-11-16):
        // only once the player has set them.
        String common = CommonSettings.extra();
        if (common != null) i.putExtra("warpzone.settings", common);
        // The player's key, as desktop games share identity.key: once it has
        // a name, every game plays as that player (launch::adopt_identity).
        // Known from an earlier login too, so a start before this session's
        // login (or offline) still hands it over (2026-11-05).
        Identity id = Identity.get();
        if (Identity.hasName(id.publicHex)) {
            i.putExtra("warpzone.identity", id.seedHex());
            // All its players with their names: the game shows the same
            // accounts as the launcher (wz_adopt_players, 2026-11-07).
            JSONArray roster = Identity.roster();
            if (roster != null) i.putExtra("warpzone.players", roster.toString());
            // Another player than this game last got from here: say so in the
            // arguments too (`--warpzone-players primary`: the adopted key is
            // the game's primary account), so a game that remembers its own
            // seat choice, or is still running with the old player, takes
            // the one picked in the launcher (CLEAR_TOP delivers it).
            if (!id.publicHex.equals(WzApp.app.prefs.getString("gave." + pkg, ""))) {
                List<String> a = args != null ? new ArrayList<>(args) : new ArrayList<>();
                if (!a.contains("--warpzone-players")) {
                    a.add("--warpzone-players");
                    a.add("primary");
                }
                i.putExtra("warpzone.args", a.toArray(new String[0]));
                i.addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP);
            }
        }
        // Vanilla mode (2026-11-24: Android starts games in vanilla mode too):
        // `--warpzone-vanilla` in the arguments and as a plain flag, which a
        // game's activity turns into WARPZONE_VANILLA. A game still running in
        // the other mode gets the start as a new intent (CLEAR_TOP), with an
        // explicit, maybe empty, argument list, so it does not keep the last.
        boolean vanilla = args != null && args.contains("--warpzone-vanilla");
        i.putExtra("warpzone.vanilla", vanilla);
        if (vanilla != WzApp.app.prefs.getBoolean("vanilla." + pkg, false)) {
            if (!i.hasExtra("warpzone.args")) i.putExtra("warpzone.args", new String[0]);
            i.addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP);
        }
        // The games it can switch to (2026-11-29): a game on Android has no
        // catalog and cannot see another game's data, so the launcher says.
        // As an extra always (WARPZONE_GAMES in the template's activity) and
        // in the arguments of a start that has some (warp, join, hand-off),
        // which every game's activity already passes on as WARPZONE_ARGS. A
        // plain Play gets no arguments for it: that would restart a running game.
        if (!vanilla) {
            String list = warpList();
            i.putExtra("warpzone.games", list);
            String[] a = i.getStringArrayExtra("warpzone.args");
            if (a != null && a.length > 0) {
                List<String> l = new ArrayList<>(java.util.Arrays.asList(a));
                l.add("--warpzone-games=" + list);
                i.putExtra("warpzone.args", l.toArray(new String[0]));
            }
        }
        return i;
    }

    /** Every game with an Android build, as the launcher has them (set with the library). */
    static volatile List<Game> all = new ArrayList<>();

    /**
     * The list for `--warpzone-games=` (crates/kit/src/warp.rs, GAMES_ARG):
     * [{"id","name","installed","version","data","features","local_players"}].
     * One line; org.json writes "/" as "\/", so no link in it reads as an invite.
     */
    static String warpList() {
        JSONArray out = new JSONArray();
        for (Game g : all) {
            try {
                JSONObject o = new JSONObject();
                o.put("id", g.id);
                o.put("name", g.name);
                String v = g.installedVersion();
                o.put("installed", v != null);
                if (v != null) o.put("version", v);
                // Installed: it checks its data itself. Else: present only when it needs none.
                boolean needs = false;
                JSONArray data = g.data();
                for (int k = 0; k < data.length(); k++) {
                    JSONObject r = data.optJSONObject(k);
                    if (r != null && !r.optBoolean("optional", false)) needs = true;
                }
                o.put("data", v != null || !needs);
                JSONObject f = g.d.optJSONObject("features"), keep = new JSONObject();
                if (f != null) for (String k : new String[] {"warp", "warp_online", "local_players", "online_players"}) if (f.has(k)) keep.put(k, f.get(k));
                o.put("features", keep);
                o.put("local_players", g.localPlayers());
                out.put(o);
            } catch (Exception ignored) {
            }
        }
        return out.toString();
    }

    /** The game was started with `i`: remember which player and which mode it got. */
    void started(Intent i) {
        WzApp.app.prefs.edit().putLong("started." + id, System.currentTimeMillis()).apply();
        if (pkg == null) return;
        android.content.SharedPreferences.Editor e = WzApp.app.prefs.edit();
        if (i.hasExtra("warpzone.identity")) e.putString("gave." + pkg, Identity.get().publicHex);
        e.putBoolean("vanilla." + pkg, i.getBooleanExtra("warpzone.vanilla", false));
        e.apply();
    }

    /** When the launcher last started this game (0: never), for the order of updates. */
    long lastStarted() {
        return WzApp.app.prefs.getLong("started." + id, 0);
    }

    /** `launch.join` / `launch.host` with `{room}` filled in. */
    List<String> args(String key, String room) {
        List<String> out = new ArrayList<>();
        JSONArray a = launch().optJSONArray(key);
        if (a == null) return out;
        for (int i = 0; i < a.length(); i++) out.add(a.optString(i).replace("{room}", room == null ? "" : room));
        return out;
    }

    /** The `[[data]]` entries: game files the player brings. */
    JSONArray data() {
        JSONArray a = d.optJSONArray("data");
        return a != null ? a : new JSONArray();
    }

    List<String> tags() {
        List<String> t = new ArrayList<>();
        String status = text("status");
        if (!status.isEmpty()) t.add(status);
        if (d.optInt("tier") >= 1) t.add(Tr.t("online"));
        JSONArray ladder = d.optJSONArray("ladder");
        if (ladder != null && ladder.length() > 0) t.add(Tr.t("ranked"));
        return t;
    }
}
