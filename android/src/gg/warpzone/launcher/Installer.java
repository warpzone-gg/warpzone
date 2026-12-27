package gg.warpzone.launcher;

import android.app.Activity;
import android.app.PendingIntent;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageInstaller;
import android.os.Build;

import org.json.JSONObject;

import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Downloads an APK from a release, checks it against the release's
 * SHA256SUMS (fetched from GitHub, not from the Warpzone server) or, for a
 * hosted release, against the hash the Warpzone server states, and hands it to
 * Android's package installer, which asks the player (an update of an app
 * Warpzone installed goes through without asking on Android 12+).
 *
 * Android does not let an app in the background open the confirm dialog
 * (2026-11-07: an install started, then the player switched away, stayed at
 * "Installing…" for good): the dialog waits until the launcher is in front
 * again ({@link #resumed}), and an install whose dialog was left without an
 * answer can be confirmed again from its "Waiting…" line ({@link #reconfirm}).
 * Every session has its own callback, so several installs do not mix.
 */
final class Installer {
    private Installer() {
    }

    interface Listener {
        void progress(String what, int percent);

        /** Called on the main thread; error is null when Android took the APK. */
        void done(String error);
    }

    /** An install handed to Android and not answered yet (main thread only). */
    private static final class Pending {
        String key, pkg;
        Listener l;
        Intent confirm;
        boolean shown;
    }

    private static final Map<Integer, Pending> sessions = new HashMap<>();
    /** Checked APKs waiting for the launcher to be in front (automatic updates). */
    private static final List<Runnable> deferred = new ArrayList<>();

    /** What the APK must hash to, from a server's word only where that is allowed. */
    private static String expectedHash(JSONObject release, JSONObject asset, String name, boolean launcher)
            throws IOException {
        if (release.optBoolean("hosted")) {
            if (launcher && !BuildConfig.OWN_SERVER)
                throw new IOException("this build only updates from its GitHub releases");
            String hash = asset.optString("sha256", "");
            if (hash.isEmpty() || hash.equals("null"))
                throw new IOException("the server states no checksum: not installing an unchecked APK");
            return hash;
        }
        String sumsUrl = release.optString("checksums", "");
        if (sumsUrl.isEmpty() || sumsUrl.equals("null"))
            throw new IOException("the release has no SHA256SUMS: not installing an unchecked APK");
        String want = Util.checksumFor(Api.text(sumsUrl), name);
        if (want == null) throw new IOException(name + " is not in the release's SHA256SUMS");
        return want;
    }

    /**
     * Download, check and install. `key` names the install for {@link #reconfirm}
     * (a game id, "launcher"); with `whenInFront` the APK is only handed to
     * Android while the launcher is in front, so an automatic update never
     * replaces a game the player is in. `expect`: the package the APK must be
     * (the game's `launch.exec.android`), or null.
     */
    static void install(final Context ctx, final String key, final String label, final JSONObject release,
            final JSONObject asset, final boolean launcher, final String expect, final boolean whenInFront, final Listener l) {
        WzApp.pool.execute(() -> {
            try {
                String name = asset.getString("name");
                if (!name.matches("[A-Za-z0-9._+-]+\\.apk")) throw new IOException("unexpected file " + name);
                String want = expectedHash(release, asset, name, launcher);
                // One directory per APK: another install running at the same time keeps its file.
                File dir = new File(new File(ctx.getCacheDir(), "apk"), name.substring(0, name.length() - 4));
                dir.mkdirs();
                // Only the part of a download that broke off stays (2026-12-17: it continues).
                File[] old = dir.listFiles();
                if (old != null) for (File f : old) if (!f.getName().startsWith(name + ".part")) f.delete();
                File apk = new File(dir, name);
                final long size = asset.optLong("size", 0);
                Api.download(asset.getString("url"), apk, size, want.toLowerCase(java.util.Locale.ROOT), (done, total) -> {
                    int pct = total > 0 ? (int) (done * 100 / total) : -1;
                    WzApp.runOnMain(() -> l.progress(Tr.f("Downloading {0} · {1}", label, Util.mb(done)), pct));
                    return true;
                });
                WzApp.runOnMain(() -> l.progress(Tr.f("Checking {0}…", label), -1));
                String got = Util.sha256(apk);
                if (!got.equalsIgnoreCase(want)) {
                    apk.delete();
                    throw new IOException(Tr.f("checksum mismatch for {0}: not installed", name));
                }
                PackageInfo pi = ctx.getPackageManager().getPackageArchiveInfo(apk.getPath(), 0);
                if (pi == null) throw new IOException(Tr.f("{0} is not a valid APK", name));
                final String pkg = pi.packageName;
                // An older release built as the game's earlier app (another package):
                // installed, the game would still show as not installed (0.3.97).
                if (expect != null && !expect.equals(pkg))
                    throw new IOException(Tr.f("{0} {1} is another app ({2}), not {3}: not installed",
                            label, release.optString("version"), pkg, expect));
                final Runnable go = () -> {
                    try {
                        commit(ctx, apk, key, pkg, l);
                    } catch (Exception e) {
                        l.done(Tr.f("Install failed: {0}", e.getMessage()));
                        WzApp.reportBug("install", e);
                    }
                };
                WzApp.runOnMain(() -> {
                    if (whenInFront && !MainActivity.inFront()) {
                        l.progress(Tr.f("{0} is ready: installs when Warpzone is open", label), -1);
                        deferred.add(go);
                    } else go.run();
                });
            } catch (final Exception e) {
                if (!(e instanceof IOException)) WzApp.reportBug("install", e);
                WzApp.runOnMain(() -> l.done(e.getMessage() != null ? e.getMessage() : e.toString()));
            }
        });
    }

    /**
     * The package each install (by key) put on the device, so a game without
     * `launch.exec.android` can be started. Per key: one game's install must
     * never name another game's package.
     */
    static final Map<String, String> packages = new HashMap<>();

    private static void commit(Context ctx, File apk, String key, String pkg, Listener l) throws IOException {
        packages.put(key, pkg);
        PackageInstaller pi = ctx.getPackageManager().getPackageInstaller();
        PackageInstaller.SessionParams params = new PackageInstaller.SessionParams(
                PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        params.setAppPackageName(pkg);
        params.setSize(apk.length());
        // Updates of what Warpzone installed: without a dialog where Android allows it.
        if (Build.VERSION.SDK_INT >= 31)
            params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
        int id = pi.createSession(params);
        try (PackageInstaller.Session s = pi.openSession(id)) {
            try (InputStream in = new FileInputStream(apk); OutputStream out = s.openWrite("base.apk", 0, apk.length())) {
                byte[] buf = new byte[65536];
                int n;
                while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
                s.fsync(out);
            }
            Intent cb = new Intent(ctx, Receiver.class).putExtra("pkg", pkg).putExtra("key", key);
            PendingIntent p = PendingIntent.getBroadcast(ctx, id, cb,
                    PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_MUTABLE);
            Pending pe = new Pending();
            pe.key = key;
            pe.pkg = pkg;
            pe.l = l;
            sessions.put(id, pe);
            l.progress(Tr.t("Installing…"), -1);
            s.commit(p.getIntentSender());
        }
    }

    /**
     * The launcher is in front: hand over what waited for that, show confirm
     * dialogs Android held back, and settle installs whose session ended
     * without a word (some Android versions send none when the dialog goes).
     */
    static void resumed(Activity a) {
        List<Runnable> run = new ArrayList<>(deferred);
        deferred.clear();
        for (Runnable r : run) r.run();
        for (Pending p : sessions.values()) {
            if (p.confirm != null && !p.shown) {
                show(a, p);
                return;
            }
        }
        WzApp.main.postDelayed(() -> settle(a), 2500);
    }

    private static void settle(Context ctx) {
        PackageInstaller pi = ctx.getPackageManager().getPackageInstaller();
        for (Integer id : new ArrayList<>(sessions.keySet())) {
            Pending p = sessions.get(id);
            if (p == null || !p.shown || pi.getSessionInfo(id) != null) continue;
            sessions.remove(id);
            boolean have;
            try {
                ctx.getPackageManager().getPackageInfo(p.pkg, 0);
                have = true;
            } catch (Exception e) {
                have = false;
            }
            p.l.done(have ? null : Tr.t("Install cancelled"));
            if (have) MainActivity.installed(p.key, p.pkg);
        }
    }

    /** Whether the install `key` waits for the player's confirmation. */
    static boolean waiting(String key) {
        for (Pending p : sessions.values()) if (p.key.equals(key) && p.confirm != null) return true;
        return false;
    }

    /** Show the confirm dialog of install `key` again (it was left without an answer). */
    static void reconfirm(Activity a, String key) {
        for (Pending p : sessions.values()) {
            if (p.key.equals(key) && p.confirm != null) {
                show(a, p);
                return;
            }
        }
    }

    private static void show(Activity a, Pending p) {
        try {
            p.shown = true;
            a.startActivity(p.confirm);
        } catch (Exception e) {
            WzApp.reportBug("install confirm", e);
        }
    }

    /** The package installer's answers: ask the player, then success or failure. */
    public static class Receiver extends BroadcastReceiver {
        @Override
        public void onReceive(Context ctx, Intent i) {
            int status = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
            int id = i.getIntExtra(PackageInstaller.EXTRA_SESSION_ID, -1);
            Pending p = sessions.get(id);
            if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                Intent confirm = i.getParcelableExtra(Intent.EXTRA_INTENT);
                if (confirm == null) return;
                confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                if (p == null) {
                    // The launcher was restarted meanwhile: try, as before.
                    ctx.startActivity(confirm);
                    return;
                }
                p.confirm = confirm;
                p.shown = false;
                p.l.progress(Tr.t("Waiting for you to confirm the install (tap here)"), -1);
                // From the background Android drops the dialog silently: then on return.
                MainActivity a = MainActivity.front();
                if (a != null) show(a, p);
                return;
            }
            sessions.remove(id);
            if (p == null) return;
            Listener l = p.l;
            if (status == PackageInstaller.STATUS_SUCCESS) {
                String pkg = i.getStringExtra("pkg");
                l.done(null);
                if (pkg != null) MainActivity.installed(p.key, pkg);
            } else if (status == PackageInstaller.STATUS_FAILURE_ABORTED) {
                l.done(Tr.t("Install cancelled"));
            } else {
                String msg = i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE);
                l.done(msg != null ? Tr.f("Android did not install it: {0}", msg) : Tr.t("Android did not install it"));
            }
        }
    }
}
