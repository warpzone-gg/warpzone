package gg.warpzone.launcher;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import org.json.JSONTokener;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.net.URLEncoder;
import java.nio.charset.StandardCharsets;

/** The few parts of the Warpzone HTTP API (docs/api.md) the Android launcher needs. */
final class Api {
    private Api() {
    }

    /** An answer the server gave on purpose (4xx/5xx with its message). */
    static class HttpError extends IOException {
        final int status;

        HttpError(int status, String msg) {
            super(msg);
            this.status = status;
        }
    }

    static String userAgent() {
        return "warpzone-android/" + WzApp.app.version + " (+https://github.com/warpzone-gg/warpzone)";
    }

    static HttpURLConnection open(String url) throws IOException {
        HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
        c.setConnectTimeout(10000);
        c.setReadTimeout(20000);
        c.setRequestProperty("User-Agent", userAgent());
        // The private beta (2026-12-21): the key goes to this launcher's own server only.
        String key = WzApp.betaKey();
        if (key != null && sameHost(url, WzApp.server())) c.setRequestProperty("X-Warpzone-Beta-Key", key);
        c.setInstanceFollowRedirects(true);
        return c;
    }

    static boolean sameHost(String a, String b) {
        try {
            return new URL(a).getHost().equalsIgnoreCase(new URL(b).getHost());
        } catch (IOException e) {
            return false;
        }
    }

    private static Object read(HttpURLConnection c) throws IOException, JSONException {
        int code = c.getResponseCode();
        InputStream in = code >= 400 ? c.getErrorStream() : c.getInputStream();
        String body = in == null ? "" : new String(Util.readAll(in), StandardCharsets.UTF_8);
        c.disconnect();
        if (code >= 400) {
            String msg = "HTTP " + code;
            try {
                JSONObject e = new JSONObject(body);
                msg = e.optString("message", e.optString("error", msg));
            } catch (JSONException ignored) {
            }
            throw new HttpError(code, msg);
        }
        return new JSONTokener(body).nextValue();
    }

    static Object get(String url) throws IOException, JSONException {
        HttpURLConnection c = open(url);
        c.setRequestProperty("Accept", "application/json");
        return read(c);
    }

    static Object post(String url, JSONObject body) throws IOException, JSONException {
        return post(url, body, null);
    }

    private static Object post(String url, JSONObject body, String token) throws IOException, JSONException {
        HttpURLConnection c = open(url);
        if (token != null) c.setRequestProperty("Authorization", "Bearer " + token);
        c.setRequestMethod("POST");
        c.setDoOutput(true);
        c.setRequestProperty("Content-Type", "application/json");
        c.setRequestProperty("Accept", "application/json");
        try (OutputStream out = c.getOutputStream()) {
            out.write(body.toString().getBytes(StandardCharsets.UTF_8));
        }
        return read(c);
    }

    static String text(String url) throws IOException {
        HttpURLConnection c = open(url);
        int code = c.getResponseCode();
        if (code >= 400) {
            c.disconnect();
            throw new HttpError(code, "HTTP " + code + " for " + url);
        }
        try (InputStream in = c.getInputStream()) {
            return new String(Util.readAll(in), StandardCharsets.UTF_8);
        } finally {
            c.disconnect();
        }
    }

    static String api(String path) {
        return WzApp.server() + "/api/v1" + path;
    }

    static String q(String s) {
        try {
            return URLEncoder.encode(s, "UTF-8");
        } catch (Exception e) {
            return s;
        }
    }

    static JSONArray games() throws IOException, JSONException {
        return (JSONArray) get(api("/games"));
    }

    /** Newest release of a game with an Android build, or null when it has none yet. */
    static JSONObject release(String game) throws IOException, JSONException {
        try {
            return (JSONObject) get(api("/games/" + q(game) + "/release?platform=android"));
        } catch (HttpError e) {
            if (e.status == 404) return null;
            throw e;
        }
    }

    static JSONArray changelog(String game) throws IOException, JSONException {
        return (JSONArray) get(api("/games/" + q(game) + "/changelog"));
    }

    static JSONArray rooms(String game) throws IOException, JSONException {
        return (JSONArray) get(api("/rooms?game=" + q(game)));
    }

    static JSONObject room(String id, String secret) throws IOException, JSONException {
        return (JSONObject) get(api("/rooms/" + q(id) + (secret != null ? "?s=" + q(secret) : "")));
    }

    /** `/games/launcher/updates`: the launcher's own newest release. */
    static JSONObject launcherUpdates() throws IOException, JSONException {
        return (JSONObject) get(api("/games/launcher/updates?current=" + q(WzApp.app.version)));
    }

    static void feedback(String game, String kind, String title, String detail) throws IOException, JSONException {
        JSONObject o = new JSONObject();
        o.put("game", game);
        o.put("kind", kind);
        o.put("title", Util.cut(title.replace('\n', ' ').trim(), 150));
        o.put("detail", Util.cut(detail, 15000));
        o.put("version", Util.cut(WzApp.app.version, 40));
        o.put("client", Util.cut(WzApp.client(), 120));
        post(api("/feedback"), o);
    }

    // ------------------------------------------------------------ account

    private static String token;
    private static String tokenServer;
    /** The account of this device's key as of the last login; null = no name yet. */
    static volatile JSONObject account;
    static volatile boolean loggedIn;

    /** Log in with the device key (challenge, signature, token); returns the account or null. */
    static synchronized JSONObject login() throws IOException, JSONException {
        Identity id = Identity.get();
        JSONObject info = (JSONObject) get(api("/info"));
        JSONObject ch = (JSONObject) post(api("/auth/challenge"), new JSONObject().put("key", id.publicHex));
        String nonce = ch.getString("nonce");
        byte[] msg = ("warpzone-login-v1\n" + info.getString("server_key") + "\n" + nonce).getBytes(StandardCharsets.UTF_8);
        JSONObject req = new JSONObject().put("key", id.publicHex).put("nonce", nonce).put("signature", Util.hex(id.sign(msg)));
        JSONObject r = (JSONObject) post(api("/auth/login"), req);
        token = r.getString("token");
        tokenServer = WzApp.server();
        account = r.optJSONObject("account");
        loggedIn = true;
        Identity.rememberAccount(id.publicHex, account);
        return account;
    }

    /** POST as the logged-in device; logs in first, and again once if the token has expired. */
    private static Object authed(String path, JSONObject body) throws IOException, JSONException {
        String t;
        synchronized (Api.class) {
            if (token == null || !WzApp.server().equals(tokenServer)) login();
            t = token;
        }
        try {
            return post(api(path), body, t);
        } catch (HttpError e) {
            if (e.status != 401) throw e;
            synchronized (Api.class) {
                login();
                t = token;
            }
            return post(api(path), body, t);
        }
    }

    /** GET of a public path, as the player once it has a name (a board then has its `me`). */
    static Object getAsPlayer(String path) throws IOException, JSONException {
        return account != null ? authedGet(path) : get(api(path));
    }

    /** GET as the logged-in device (see {@link #authed}). */
    private static Object authedGet(String path) throws IOException, JSONException {
        String t;
        synchronized (Api.class) {
            if (token == null || !WzApp.server().equals(tokenServer)) login();
            t = token;
        }
        for (int attempt = 0; ; attempt++) {
            HttpURLConnection c = open(api(path));
            c.setRequestProperty("Authorization", "Bearer " + t);
            c.setRequestProperty("Accept", "application/json");
            try {
                return read(c);
            } catch (HttpError e) {
                if (e.status != 401 || attempt > 0) throw e;
                synchronized (Api.class) {
                    login();
                    t = token;
                }
            }
        }
    }

    /** What the player's other devices offer of `game`'s files (Transfer). */
    static JSONArray transfers(String game) throws IOException, JSONException {
        return (JSONArray) authedGet("/transfers?game=" + q(game));
    }

    /** PUT or DELETE as the logged-in device (see {@link #authed}). */
    private static Object authedSend(String method, String path, JSONObject body) throws IOException, JSONException {
        String t;
        synchronized (Api.class) {
            if (token == null || !WzApp.server().equals(tokenServer)) login();
            t = token;
        }
        for (int attempt = 0; ; attempt++) {
            HttpURLConnection c = open(api(path));
            c.setRequestMethod(method);
            c.setRequestProperty("Authorization", "Bearer " + t);
            c.setRequestProperty("Accept", "application/json");
            if (body != null) {
                c.setDoOutput(true);
                c.setRequestProperty("Content-Type", "application/json");
                try (OutputStream out = c.getOutputStream()) {
                    out.write(body.toString().getBytes(StandardCharsets.UTF_8));
                }
            }
            try {
                return read(c);
            } catch (HttpError e) {
                if (e.status != 401 || attempt > 0) throw e;
                synchronized (Api.class) {
                    login();
                    t = token;
                }
            }
        }
    }

    /** Offer (or renew the offer of) game files to the player's other devices (Transfer.Sender). */
    static JSONObject offerTransfer(JSONObject offer) throws IOException, JSONException {
        return (JSONObject) authedSend("PUT", "/transfers/" + q(offer.getString("id")), offer);
    }

    static void withdrawTransfer(String id) throws IOException, JSONException {
        authedSend("DELETE", "/transfers/" + q(id), null);
    }

    /** Ask the player's other devices for files of `data` this phone misses (they offer them again). */
    static void wantTransfer(String game, String data, JSONArray missing, String device) throws IOException, JSONException {
        authedSend("PUT", "/transfers/wants/" + q(game) + "/" + q(data), new JSONObject().put("missing", missing).put("device", device));
    }

    static void unwantTransfer(String game, String data) throws IOException, JSONException {
        authedSend("DELETE", "/transfers/wants/" + q(game) + "/" + q(data), null);
    }

    /** Claim a player name for this device. */
    static JSONObject register(String username) throws IOException, JSONException {
        JSONObject a;
        try {
            a = (JSONObject) authed("/accounts", new JSONObject().put("username", username));
        } catch (HttpError e) {
            // The claim may have arrived while its answer got lost: ask who this key is now.
            if (e.status != 409) throw e;
            JSONObject mine = login();
            if (mine == null) throw e;
            return mine;
        }
        account = a;
        Identity.rememberAccount(Identity.get().publicHex, a);
        return a;
    }

    /** A code another device redeems to play as this account (valid 10 minutes). */
    static String linkCode() throws IOException, JSONException {
        return ((JSONObject) authed("/accounts/me/link-code", new JSONObject())).getString("code");
    }

    /** Join the account of another device with its link code. */
    static JSONObject link(String code) throws IOException, JSONException {
        JSONObject a = (JSONObject) authed("/accounts/link", new JSONObject().put("code", code.trim()));
        account = a;
        Identity.rememberAccount(Identity.get().publicHex, a);
        return a;
    }

    /** How many devices (keys) play as this device's account, this one included. */
    static int deviceCount() throws IOException, JSONException {
        return ((JSONArray) authedGet("/accounts/me/keys")).length();
    }

    /**
     * This device stops playing as its account (the other devices keep it): its
     * key is taken off the account and is nameless afterwards. The server refuses
     * it for the account's only device (delete it then).
     */
    static void unlinkThisDevice() throws IOException, JSONException {
        authedSend("DELETE", "/accounts/me/keys/" + q(Identity.get().publicHex), null);
        account = null;
        Identity.rememberAccount(Identity.get().publicHex, null);
    }

    /** Delete this device's account for good, on every device. */
    static void deleteAccount() throws IOException, JSONException {
        authedSend("DELETE", "/accounts/me", null);
        account = null;
        Identity.rememberAccount(Identity.get().publicHex, null);
    }

    /** Another name for this device's account; every linked device follows. */
    static JSONObject rename(String username) throws IOException, JSONException {
        JSONObject a = (JSONObject) authed("/accounts/me/rename", new JSONObject().put("username", username));
        account = a;
        Identity.rememberAccount(Identity.get().publicHex, a);
        return a;
    }

    static void serverChanged() {
        synchronized (Api.class) {
            token = null;
        }
        account = null;
        loggedIn = false;
    }

    interface Progress {
        /** Return false to cancel. */
        boolean update(long done, long total);
    }

    /**
     * Download `url` into `to`. Resumable (2026-12-17): the bytes go to
     * `<to>.part`; a connection that breaks off is picked up again where it
     * stopped (an HTTP range; a server that sends the whole file starts it
     * over), up to {@link #RETRIES} times in a row without progress, and a
     * part an earlier attempt left (the app was closed, the network gone for
     * longer) is continued when `<to>.part.src` names the same URL and `tag`
     * (the expected hash). The caller checks the hash.
     */
    static void download(String url, File to, long expected, String tag, Progress p) throws IOException {
        File part = new File(to.getPath() + ".part");
        File src = new File(to.getPath() + ".part.src");
        String want = url + "\n" + tag;
        String had = null;
        if (src.isFile()) {
            try (InputStream i = new java.io.FileInputStream(src)) {
                had = new String(Util.readAll(i), StandardCharsets.UTF_8);
            } catch (IOException ignored) {
            }
        }
        if (!want.equals(had)) {
            part.delete();
            try (OutputStream o = new FileOutputStream(src)) {
                o.write(want.getBytes(StandardCharsets.UTF_8));
            }
        }
        int failures = 0;
        while (true) {
            long before = part.length();
            try {
                downloadPart(url, part, expected, p);
                break;
            } catch (Broken e) {
                failures = part.length() > before ? 0 : failures + 1;
                if (failures > RETRIES) throw new IOException(e.getMessage() + " (" + Util.mb(part.length()) + " kept, it continues next time)");
                try {
                    Thread.sleep(1000L << Math.min(failures, 4));
                } catch (InterruptedException ie) {
                    throw new IOException("cancelled");
                }
            }
        }
        if (expected > 0 && part.length() != expected) {
            part.delete();
            throw new IOException("download incomplete (" + part.length() + " of " + expected + " bytes)");
        }
        to.delete();
        if (!part.renameTo(to)) throw new IOException("could not save " + to.getName());
        src.delete();
    }

    /** Attempts in a row without progress before a download gives up. */
    static final int RETRIES = 5;

    /** The connection broke: worth another attempt. */
    static final class Broken extends IOException {
        Broken(String m) {
            super(m);
        }
    }

    private static void downloadPart(String url, File part, long expected, Progress p) throws IOException {
        long have = part.length();
        HttpURLConnection c;
        int code;
        try {
            c = open(url);
            c.setReadTimeout(30000);
            if (have > 0) c.setRequestProperty("Range", "bytes=" + have + "-");
            code = c.getResponseCode();
        } catch (IOException e) {
            throw new Broken(e.getMessage() != null ? e.getMessage() : e.toString());
        }
        long start;
        String cr = c.getHeaderField("Content-Range");
        if (code == 206 && have > 0 && cr != null && cr.startsWith("bytes " + have + "-")) {
            start = have;
        } else if (code == 200) {
            start = 0;
        } else if ((code == 206 || code == 416) && have > 0) {
            c.disconnect();
            part.delete();
            throw new Broken("HTTP " + code + " for the rest, starting over");
        } else {
            c.disconnect();
            if (code >= 500) throw new Broken("download failed: HTTP " + code);
            throw new HttpError(code, "download failed: HTTP " + code);
        }
        long len = c.getContentLengthLong();
        long total = len > 0 ? start + len : expected;
        long done = start;
        try (InputStream in = c.getInputStream(); OutputStream out = new FileOutputStream(part, start > 0)) {
            byte[] buf = new byte[65536];
            int n;
            long lastReport = -1;
            while (true) {
                try {
                    n = in.read(buf);
                } catch (IOException e) {
                    throw new Broken(e.getMessage() != null ? e.getMessage() : e.toString());
                }
                if (n < 0) break;
                out.write(buf, 0, n);
                done += n;
                if (lastReport < 0 || done - lastReport > 256 * 1024 || done == total) {
                    lastReport = done;
                    if (!p.update(done, total)) throw new IOException("cancelled");
                }
            }
        } finally {
            c.disconnect();
        }
        if (len > 0 && done < start + len) throw new Broken("the connection broke off");
    }
}
