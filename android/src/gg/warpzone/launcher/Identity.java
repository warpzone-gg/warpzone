package gg.warpzone.launcher;

import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.security.SecureRandom;

/**
 * This device's Warpzone identity: one Ed25519 key, the login (no password,
 * no e-mail), kept as a hex seed in the app's private files like the
 * desktop's identity.key. Games started from here get it (`--warpzone-identity`
 * in `warpzone.args`) once it has a player name, so on Android, too, every
 * game plays as the same player.
 */
final class Identity {
    final byte[] seed;
    final String publicHex;

    private Identity(byte[] seed) {
        this.seed = seed;
        this.publicHex = Util.hex(Ed25519.publicKey(seed));
    }

    private static Identity cached;

    private static File file() {
        return new File(WzApp.app.getFilesDir(), "identity.key");
    }

    /** Where the keys of the other players of this device wait: players/<public key>.key. */
    private static File shelf() {
        return new File(WzApp.app.getFilesDir(), "players");
    }

    /**
     * Another player on this device: the current key goes onto the shelf, and
     * the given one (a public key from {@link #shelved}) or, with null, a new key
     * becomes this device's login. The caller logs in again.
     *
     * Only a key known to have no account is dropped instead of shelved
     * (2026-12-11: offline there is no login to ask, and the switch threw the
     * current player's key away; the player was gone from the device and could
     * not be switched back to). Offline, what the last login recorded decides,
     * and a key nothing is known about is kept.
     */
    static synchronized void switchTo(String publicHex) throws java.io.IOException {
        Identity cur = get();
        File dir = shelf();
        if (!dir.isDirectory() && !dir.mkdirs()) throw new java.io.IOException("cannot keep the players");
        if (!knownNameless(cur.publicHex)) {
            write(new File(dir, cur.publicHex + ".key"), cur.seedHex());
            String name = currentName();
            android.content.SharedPreferences.Editor e = WzApp.app.prefs.edit();
            if (name != null) e.putString("player." + cur.publicHex, name);
            else e.remove("player." + cur.publicHex);
            e.apply();
        }
        byte[] seed;
        File from = publicHex != null ? new File(dir, publicHex + ".key") : null;
        if (from != null) {
            seed = Util.unhex(new String(Util.readAll(from), StandardCharsets.UTF_8).trim());
            if (seed == null || seed.length != 32) throw new java.io.IOException("that player's key is damaged");
        } else {
            seed = new byte[32];
            new SecureRandom().nextBytes(seed);
        }
        write(file(), Util.hex(seed));
        cached = new Identity(seed);
        rememberNamed(cached.publicHex, from != null);
        if (from != null) {
            from.delete();
            String name = WzApp.app.prefs.getString("player." + publicHex, "");
            android.content.SharedPreferences.Editor e = WzApp.app.prefs.edit().remove("player." + publicHex);
            if (!name.isEmpty()) e.putString("name." + publicHex, name);
            e.apply();
        }
    }

    /**
     * Whether this key is known to have no account: this session's login said
     * so, or, without one, the last login that was recorded for it. A key no
     * login has seen yet is not known to be nameless.
     */
    private static boolean knownNameless(String publicHex) {
        if (Api.loggedIn) return Api.account == null;
        android.content.SharedPreferences p = WzApp.app.prefs;
        return p.contains("named." + publicHex) && !p.getBoolean("named." + publicHex, false);
    }

    /**
     * The current player's name as best known: this session's login, else the
     * one the last login (or the shelf) left for this key — so the launcher
     * shows and switches the player offline too. Null without a name.
     */
    static String currentName() {
        if (Api.loggedIn) {
            org.json.JSONObject a = Api.account;
            String n = a != null ? a.optString("username", "") : "";
            return n.isEmpty() ? null : n;
        }
        String pub = get().publicHex;
        if (!WzApp.app.prefs.getBoolean("named." + pub, false)) return null;
        String n = WzApp.app.prefs.getString("name." + pub, "");
        return n.isEmpty() ? null : n;
    }

    /** The other players of this device: public key and last known name. */
    static synchronized java.util.List<String[]> shelved() {
        java.util.List<String[]> out = new java.util.ArrayList<>();
        File[] fs = shelf().listFiles();
        if (fs == null) return out;
        java.util.Arrays.sort(fs);
        for (File f : fs) {
            String n = f.getName();
            if (!n.endsWith(".key")) continue;
            String pub = n.substring(0, n.length() - 4);
            out.add(new String[] {pub, WzApp.app.prefs.getString("player." + pub, pub.substring(0, 8))});
        }
        return out;
    }

    /**
     * Whether this key has a player name: from this session's login, else as
     * the last login (or a shelved player's) left it — so a game started
     * before the login came back, or offline, still plays as this player.
     */
    static boolean hasName(String publicHex) {
        if (Api.loggedIn) return Api.account != null;
        return WzApp.app.prefs.getBoolean("named." + publicHex, false);
    }

    /** What the last login said about this key. */
    static void rememberNamed(String publicHex, boolean named) {
        WzApp.app.prefs.edit().putBoolean("named." + publicHex, named).apply();
    }

    /** What the last login said about this key: whether it has a name, and which. */
    static void rememberAccount(String publicHex, org.json.JSONObject a) {
        android.content.SharedPreferences.Editor e = WzApp.app.prefs.edit().putBoolean("named." + publicHex, a != null);
        String name = a != null ? a.optString("username", "") : "";
        if (!name.isEmpty()) e.putString("name." + publicHex, name).putLong("aid." + publicHex, a.optLong("id", 0));
        else e.remove("name." + publicHex).remove("aid." + publicHex);
        e.apply();
    }

    /**
     * Every named player of this device for a game (`warpzone.players`, see
     * crates/core/src/launch.rs adopt_players), the current one first, so a
     * game's account list is the launcher's (2026-11-07). Null when the
     * current player has no name yet (then the game keeps its own key).
     */
    static synchronized org.json.JSONArray roster() {
        Identity cur = get();
        if (!hasName(cur.publicHex)) return null;
        org.json.JSONArray out = new org.json.JSONArray();
        try {
            String name = Api.loggedIn && Api.account != null ? Api.account.optString("username", "") : WzApp.app.prefs.getString("name." + cur.publicHex, "");
            long aid = Api.loggedIn && Api.account != null ? Api.account.optLong("id", 0) : WzApp.app.prefs.getLong("aid." + cur.publicHex, 0);
            out.put(player(cur.seedHex(), name, aid, WzApp.server()));
            for (String[] p : shelved()) {
                String seed;
                try {
                    seed = new String(Util.readAll(new File(shelf(), p[0] + ".key")), StandardCharsets.UTF_8).trim();
                } catch (Exception e) {
                    continue;
                }
                String server = WzApp.app.getSharedPreferences("player-" + p[0].substring(0, 16), android.content.Context.MODE_PRIVATE)
                        .getString("server", WzApp.app.prefs.getString("server", ""));
                out.put(player(seed, WzApp.app.prefs.getString("player." + p[0], ""), WzApp.app.prefs.getLong("aid." + p[0], 0), server));
            }
        } catch (org.json.JSONException e) {
            return null;
        }
        return out;
    }

    private static org.json.JSONObject player(String seed, String name, long aid, String server) throws org.json.JSONException {
        org.json.JSONObject o = new org.json.JSONObject().put("seed", seed);
        if (name != null && !name.isEmpty()) o.put("name", name);
        if (aid > 0) o.put("account_id", aid);
        server = server == null ? "" : server.trim();
        if (!server.isEmpty()) o.put("server", server);
        return o;
    }

    /** Forget a shelved player on this device (its key is gone from here). */
    static synchronized void forget(String publicHex) {
        new File(shelf(), publicHex + ".key").delete();
        WzApp.app.prefs.edit().remove("player." + publicHex).apply();
    }

    /** Remember the name of a shelved player as the server knows it now. */
    static void named(String publicHex, String name) {
        WzApp.app.prefs.edit().putString("player." + publicHex, name).apply();
    }

    private static void write(File f, String text) throws java.io.IOException {
        File tmp = new File(f.getPath() + ".tmp");
        try (FileOutputStream out = new FileOutputStream(tmp)) {
            out.write(text.getBytes(StandardCharsets.UTF_8));
            out.getFD().sync();
        }
        if (!tmp.renameTo(f)) throw new java.io.IOException("cannot save the device key");
    }

    static synchronized Identity get() {
        if (cached != null) return cached;
        File f = file();
        byte[] seed = null;
        try {
            if (f.exists()) seed = Util.unhex(new String(Util.readAll(f), StandardCharsets.UTF_8));
        } catch (Exception ignored) {
        }
        if (seed == null || seed.length != 32) {
            seed = new byte[32];
            new SecureRandom().nextBytes(seed);
            File tmp = new File(f.getPath() + ".tmp");
            try (FileOutputStream out = new FileOutputStream(tmp)) {
                out.write(Util.hex(seed).getBytes(StandardCharsets.UTF_8));
                out.getFD().sync();
            } catch (Exception e) {
                throw new IllegalStateException("cannot save the device key", e);
            }
            if (!tmp.renameTo(f)) throw new IllegalStateException("cannot save the device key");
        }
        cached = new Identity(seed);
        return cached;
    }

    byte[] sign(byte[] msg) {
        return Ed25519.sign(seed, msg);
    }

    String seedHex() {
        return Util.hex(seed);
    }
}
