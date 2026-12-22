package gg.warpzone.launcher;

import android.app.Application;
import android.content.SharedPreferences;
import android.content.pm.PackageInfo;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;

import org.json.JSONObject;

import java.io.File;
import java.io.FileOutputStream;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Process-wide state: settings, the worker pool and the crash reporter.
 *
 * Faults go where the desktop launcher's go: to the server's feedback API
 * (`POST /api/v1/feedback`, game "warpzone", kind "crash" or "bug"), which
 * keeps them and passes them on to whoever looks after Warpzone. A crash is
 * written to a file first and sent on the next start, so a dying process
 * never waits for the network.
 */
public class WzApp extends Application {
    /** The server this build talks to (android/build.sh). */
    public static final String DEFAULT_SERVER = BuildConfig.DEFAULT_SERVER;

    static WzApp app;
    static final Handler main = new Handler(Looper.getMainLooper());
    static final ExecutorService pool = Executors.newFixedThreadPool(4);

    SharedPreferences prefs;
    String version = "?";
    long versionCode;

    @Override
    public void onCreate() {
        super.onCreate();
        app = this;
        prefs = getSharedPreferences("warpzone", MODE_PRIVATE);
        try {
            PackageInfo pi = getPackageManager().getPackageInfo(getPackageName(), 0);
            version = pi.versionName;
            versionCode = pi.getLongVersionCode();
        } catch (Exception ignored) {
        }
        final Thread.UncaughtExceptionHandler previous = Thread.getDefaultUncaughtExceptionHandler();
        Thread.setDefaultUncaughtExceptionHandler((t, e) -> {
            try {
                writeCrash(t, e);
            } catch (Throwable ignored) {
            }
            if (previous != null) previous.uncaughtException(t, e);
            else System.exit(2);
        });
        sendPendingCrash();
    }

    static String server() {
        String s = playerPrefs().getString("server", app.prefs.getString("server", DEFAULT_SERVER)).trim();
        while (s.endsWith("/")) s = s.substring(0, s.length() - 1);
        return s.isEmpty() ? DEFAULT_SERVER : s;
    }

    /** The private beta key the player entered (2026-12-21), or null. */
    static String betaKey() {
        String k = app.prefs.getString("beta_key", "").trim();
        return k.isEmpty() ? null : k;
    }

    static void setBetaKey(String key) {
        if (key == null || key.trim().isEmpty()) app.prefs.edit().remove("beta_key").apply();
        else app.prefs.edit().putString("beta_key", key.trim()).apply();
    }

    static boolean reportCrashes() {
        return playerPrefs().getBoolean("report_crashes", app.prefs.getBoolean("report_crashes", true));
    }

    /**
     * The current player's own launcher settings (2026-11-06: each player
     * has theirs; 2026-11-07: every setting, none is the device's): a
     * preferences file per player key. The first player to open one adopts the
     * settings this device had before players had their own; a setting a
     * player has never set (server, crash reports) reads as the device's
     * value from before.
     */
    static SharedPreferences playerPrefs() {
        String id = Identity.get().publicHex.substring(0, 16);
        SharedPreferences p = app.getSharedPreferences("player-" + id, MODE_PRIVATE);
        if (!p.getBoolean("_init", false)) {
            SharedPreferences.Editor e = p.edit().putBoolean("_init", true);
            if (!app.prefs.getBoolean("player_prefs_adopted", false)) {
                if (app.prefs.contains("tile_action")) e.putString("tile_action", app.prefs.getString("tile_action", "details"));
                if (app.prefs.contains("warp_by_default")) e.putBoolean("warp_by_default", app.prefs.getBoolean("warp_by_default", false));
                app.prefs.edit().putBoolean("player_prefs_adopted", true).apply();
            }
            e.apply();
        }
        return p;
    }

    /** "warpzone-android 0.1.6 (Android 14, API 34, Google Pixel 7)": no personal data. */
    static String client() {
        return "warpzone-android " + app.version + " (Android " + Build.VERSION.RELEASE + ", API "
                + Build.VERSION.SDK_INT + ", " + Build.MANUFACTURER + " " + Build.MODEL + ")";
    }

    static void runOnMain(Runnable r) {
        main.post(r);
    }

    private File crashFile() {
        return new File(getFilesDir(), "crash.txt");
    }

    private void writeCrash(Thread t, Throwable e) throws Exception {
        StringWriter sw = new StringWriter();
        e.printStackTrace(new PrintWriter(sw));
        String title = "Android launcher crash: " + headline(e);
        JSONObject o = new JSONObject();
        o.put("title", title);
        o.put("detail", "thread " + t.getName() + "\n" + sw);
        try (FileOutputStream out = new FileOutputStream(crashFile())) {
            out.write(o.toString().getBytes(StandardCharsets.UTF_8));
        }
    }

    /** Exception class and the first frame of our own code: stable across devices, so repeats are counted. */
    static String headline(Throwable e) {
        Throwable root = e;
        while (root.getCause() != null && root.getCause() != root) root = root.getCause();
        String where = "";
        for (StackTraceElement f : root.getStackTrace()) {
            if (f.getClassName().startsWith("gg.warpzone.launcher")) {
                where = " at " + f.getClassName().replace("gg.warpzone.launcher.", "") + "." + f.getMethodName()
                        + ":" + f.getLineNumber();
                break;
            }
        }
        String s = root.getClass().getSimpleName() + where;
        return s.length() > 150 ? s.substring(0, 150) : s;
    }

    private void sendPendingCrash() {
        final File f = crashFile();
        if (!f.exists()) return;
        pool.execute(() -> {
            try {
                JSONObject o = new JSONObject(new String(Util.readAll(f), StandardCharsets.UTF_8));
                if (reportCrashes()) Api.feedback("warpzone", "crash", o.getString("title"), o.getString("detail"));
                f.delete();
            } catch (java.io.IOException offline) {
                // Kept for the next start.
            } catch (Exception broken) {
                f.delete();
            }
        });
    }

    /**
     * A fault that is not the player's or the network's (a bug in the
     * launcher, an answer it cannot read): reported in the background, at
     * most once per title and run.
     */
    static void reportBug(String what, Throwable e) {
        if (!reportCrashes() || e instanceof java.io.IOException) return;
        final String title = ("Android launcher: " + what + ": " + headline(e));
        synchronized (reported) {
            if (!reported.add(title)) return;
        }
        StringWriter sw = new StringWriter();
        e.printStackTrace(new PrintWriter(sw));
        final String detail = sw.toString();
        pool.execute(() -> {
            try {
                Api.feedback("warpzone", "bug", title, detail);
            } catch (Exception ignored) {
            }
        });
    }

    private static final java.util.HashSet<String> reported = new java.util.HashSet<>();
}
