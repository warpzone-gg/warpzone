package gg.warpzone.launcher;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Bundle;
import android.provider.Settings;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.EditorInfo;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.SeekBar;
import android.widget.Switch;
import android.widget.TextView;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.File;
import java.io.FileOutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * The whole launcher: one activity, four tabs (Library, Rooms, Feedback,
 * Settings) and a game page, built in code. It shows only games with an
 * Android build (`install.assets.android` in the descriptor).
 */
public class MainActivity extends Activity {
    static MainActivity live;
    /** Between onResume and onPause: only then may the launcher open Android's install dialog. */
    private static boolean resumed;

    static boolean inFront() {
        return resumed && live != null;
    }

    static MainActivity front() {
        return inFront() ? live : null;
    }

    private enum Tab {
        LIBRARY(Tr.k("Library")), ROOMS(Tr.k("Rooms")), SCORES(Tr.k("Scores")), FEEDBACK(Tr.k("Feedback")), SETTINGS(Tr.k("Settings"));

        final String label;

        Tab(String l) {
            label = l;
        }
    }

    private final List<Game> games = new ArrayList<>();
    /** Every game of the catalog, also those without an Android build: the Scores tab shows them all. */
    private final List<JSONObject> catalog = new ArrayList<>();
    private final Scores scores = new Scores(this::renderIfIdle);
    private boolean loaded, loading, online = true;
    private String loadError;
    private Tab tab = Tab.LIBRARY;
    /** The open game page, or null. */
    private Game page;
    private final Map<String, JSONArray> changelogs = new HashMap<>();
    private final Map<String, JSONArray> rooms = new HashMap<>();
    private long roomsAt;
    private boolean roomsLoading;
    /** Settings: the server address is shown (it is out of the way until asked for). */
    private boolean showServer;
    private JSONObject launcherRelease;
    private JSONObject launcherAsset;
    private long updateCheckedAt;
    private String launcherBusy;

    private FrameLayout content;
    private LinearLayout tabBar, banner;
    private TextView status;
    private ScrollView scroll;
    private final Map<String, TileView> tiles = new HashMap<>();
    private TextView pageBusy;
    private ProgressBar pageBar;
    // Feedback form, kept across re-renders.
    private String fbGame = "warpzone", fbKind = "bug", fbTitle = "", fbDetail = "", fbStatus;
    private String codeInput = "";
    // Player name and link code (Settings), kept across re-renders.
    private JSONArray launcherChanges;
    private String nameInput = "", linkInput = "", renameInput = "", linkCode, accountBusy;
    private TextView who;
    private final Map<String, Integer> scrollPos = new HashMap<>();
    private String shown = "";

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        live = this;
        Ui.ctx = this;
        LinearLayout root = Ui.column();
        root.setBackgroundColor(Ui.BG);

        LinearLayout top = Ui.row();
        top.setBackgroundColor(Ui.BAR);
        top.setPadding(Ui.dp(18), Ui.dp(12), Ui.dp(14), Ui.dp(12));
        TextView word = Ui.text("WARPZONE", 21, Color.WHITE);
        word.setTypeface(Typeface.create("sans-serif-black", Typeface.NORMAL));
        word.setLetterSpacing(0.04f);
        top.addView(word, Ui.weight(1));
        // Who plays: the player name, or the way to choose one.
        who = Ui.text("", 14, Ui.TEXT);
        who.setPadding(Ui.dp(8), Ui.dp(4), Ui.dp(10), Ui.dp(4));
        // With other players on this device the name is the switch (2026-11-06).
        who.setOnClickListener(v -> {
            if (Identity.currentName() != null && !Identity.shelved().isEmpty()) {
                playerMenu(v);
                return;
            }
            tab = Tab.SETTINGS;
            page = null;
            render();
        });
        top.addView(who, Ui.wrap());
        status = Ui.text("", 13, Ui.OK);
        top.addView(status, Ui.wrap());
        root.addView(top, Ui.fill());
        View line = new View(this);
        line.setBackgroundColor(Ui.LINE);
        root.addView(line, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, Ui.dp(1)));

        banner = Ui.row();
        banner.setVisibility(View.GONE);
        banner.setBackgroundColor(0xff241f46);
        banner.setPadding(Ui.dp(16), Ui.dp(8), Ui.dp(12), Ui.dp(8));
        root.addView(banner, Ui.fill());

        content = new FrameLayout(this);
        root.addView(content, new LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1));

        tabBar = Ui.row();
        tabBar.setBackgroundColor(Ui.BAR);
        tabBar.setPadding(Ui.dp(8), Ui.dp(6), Ui.dp(8), Ui.dp(8));
        root.addView(tabBar, Ui.fill());
        setContentView(root);

        if (sending.isEmpty() && preparing.isEmpty()) TransferSend.clearScratch(this);
        keepAwake();
        readCache();
        loadGames();
        login();
        handle(getIntent());
        render();
    }

    @Override
    protected void onDestroy() {
        if (live == this) live = null;
        if (isFinishing()) {
            for (TransferSend t : sending.values()) t.stop();
            sending.clear();
        }
        super.onDestroy();
    }

    @Override
    protected void onResume() {
        super.onResume();
        Ui.ctx = this;
        resumed = true;
        Installer.resumed(this);
        // Installs and uninstalls happen outside: badges and buttons follow.
        render();
        if (sendAfterGrant != null && android.os.Build.VERSION.SDK_INT >= 30) sendAfterStorage();
        if (System.currentTimeMillis() - updateCheckedAt > 30 * 60 * 1000L) checkLauncherUpdate(false);
        if (loaded && !loading && System.currentTimeMillis() - roomsAt > 15000) loadGames();
    }

    @Override
    protected void onPause() {
        resumed = false;
        super.onPause();
    }

    @Override
    protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        setIntent(i);
        handle(i);
    }

    @Override
    public void onConfigurationChanged(Configuration c) {
        super.onConfigurationChanged(c);
        shown = "";
        render();
    }

    @Override
    public void onBackPressed() {
        if (page != null) {
            page = null;
            render();
        } else if (tab != Tab.LIBRARY) {
            tab = Tab.LIBRARY;
            render();
        } else {
            super.onBackPressed();
        }
    }

    @Override
    public boolean onKeyDown(int code, KeyEvent e) {
        // Controllers: B is back (as on the Deck), shoulder buttons switch tabs.
        if (code == KeyEvent.KEYCODE_BUTTON_B) {
            onBackPressed();
            return true;
        }
        // Y on a library tile: the game's page, whatever choosing the tile does.
        if (code == KeyEvent.KEYCODE_BUTTON_Y && getCurrentFocus() instanceof TileView && page == null) {
            openPage(((TileView) getCurrentFocus()).game);
            return true;
        }
        if (code == KeyEvent.KEYCODE_BUTTON_L1 || code == KeyEvent.KEYCODE_BUTTON_R1) {
            int n = Tab.values().length, d = code == KeyEvent.KEYCODE_BUTTON_R1 ? 1 : n - 1;
            tab = Tab.values()[(tab.ordinal() + d) % n];
            page = null;
            render();
            return true;
        }
        return super.onKeyDown(code, e);
    }

    // ---------------------------------------------------------------- data

    private File cacheFile() {
        return new File(getFilesDir(), "games.json");
    }

    private void readCache() {
        try {
            File f = cacheFile();
            if (f.exists()) setGames(new JSONArray(new String(Util.readAll(f), StandardCharsets.UTF_8)), false);
        } catch (Exception e) {
            cacheFile().delete();
        }
    }

    private void setGames(JSONArray all, boolean fresh) {
        Map<String, Game> old = new HashMap<>();
        for (Game g : games) old.put(g.id, g);
        games.clear();
        catalog.clear();
        for (int i = 0; i < all.length(); i++) {
            JSONObject d = all.optJSONObject(i);
            if (d != null) catalog.add(d);
            if (d == null || !Game.onAndroid(d)) continue;
            Game g = new Game(d);
            Game prev = old.get(g.id);
            if (prev != null) {
                g.release = prev.release;
                g.busy = prev.busy;
                g.progress = prev.progress;
            }
            JSONObject rel = d.optJSONObject("_release");
            if (g.release == null && rel != null) g.release = rel;
            games.add(g);
        }
        // Older launchers gave one install's package to every game without
        // `launch.exec.android`: a learnt package another game names as its own is dropped.
        Map<String, String> own = new HashMap<>();
        for (Game g : games) {
            JSONObject exec = g.launch().optJSONObject("exec");
            String p = exec != null ? exec.optString("android", "") : "";
            if (!p.isEmpty()) own.put(p, g.id);
        }
        for (Game g : games) {
            String claimed = g.pkg != null ? own.get(g.pkg) : null;
            if (claimed != null && !claimed.equals(g.id)) {
                g.pkg = null;
                WzApp.app.prefs.edit().remove("pkg." + g.id).apply();
            }
        }
        // By the title SteamGridDB has for the game (its own name without one).
        games.sort(java.util.Comparator.comparing((Game g) -> Titles.sortName(g).toLowerCase(java.util.Locale.ROOT))
                .thenComparing(g -> g.id));
        Game.all = new ArrayList<>(games);
        // The open page follows, or it would keep showing the old object, such
        // as an install that finished on the new one.
        if (page != null) {
            Game now = game(page.id);
            if (now != null) page = now;
        }
        loaded = fresh || loaded || !games.isEmpty();
    }

    private void loadGames() {
        if (loading) return;
        loading = true;
        WzApp.pool.execute(() -> {
            JSONArray all = null;
            String err = null;
            Map<String, JSONObject> rels = new HashMap<>();
            Map<String, JSONArray> rms = new HashMap<>();
            try {
                all = Api.games();
                for (int i = 0; i < all.length(); i++) {
                    JSONObject d = all.getJSONObject(i);
                    if (!Game.onAndroid(d)) continue;
                    String id = d.getString("id");
                    Titles.refresh(d.optLong("steamgriddb", 0));
                    JSONObject r = Api.release(id);
                    if (r != null) {
                        rels.put(id, r);
                        d.put("_release", r);
                    }
                    try {
                        rms.put(id, Api.rooms(id));
                    } catch (Api.HttpError e) {
                        rms.put(id, new JSONArray());
                    }
                }
                try (FileOutputStream out = new FileOutputStream(cacheFile())) {
                    out.write(all.toString().getBytes(StandardCharsets.UTF_8));
                }
            } catch (Exception e) {
                err = e instanceof java.io.IOException ? "offline" : e.toString();
                if (!(e instanceof java.io.IOException)) WzApp.reportBug("game list", e);
            }
            final JSONArray res = all;
            final String error = err;
            WzApp.runOnMain(() -> {
                loading = false;
                online = error == null;
                loadError = error;
                if (res != null) {
                    setGames(res, true);
                    for (Game g : games) if (rels.containsKey(g.id)) g.release = rels.get(g.id);
                    rooms.clear();
                    rooms.putAll(rms);
                    roomsAt = System.currentTimeMillis();
                }
                loaded = true;
                renderIfIdle();
                if (res != null) autoUpdate();
            });
        });
    }

    private void loadRooms() {
        if (roomsLoading) return;
        roomsLoading = true;
        final List<String> ids = new ArrayList<>();
        for (Game g : games) ids.add(g.id);
        WzApp.pool.execute(() -> {
            Map<String, JSONArray> rms = new HashMap<>();
            boolean ok = true;
            for (String id : ids) {
                try {
                    rms.put(id, Api.rooms(id));
                } catch (Exception e) {
                    ok = false;
                    if (!(e instanceof java.io.IOException)) WzApp.reportBug("rooms", e);
                }
            }
            final boolean fine = ok;
            WzApp.runOnMain(() -> {
                roomsLoading = false;
                boolean changed = online != fine;
                online = fine;
                if (fine) {
                    changed |= !sameRooms(rooms, rms);
                    rooms.clear();
                    rooms.putAll(rms);
                    roomsAt = System.currentTimeMillis();
                }
                // Only a real change rebuilds the page: the 15 s poll must not flicker it.
                if (changed && (tab == Tab.ROOMS || page != null)) renderIfIdle();
            });
        });
    }

    private static boolean sameRooms(Map<String, JSONArray> a, Map<String, JSONArray> b) {
        if (!a.keySet().equals(b.keySet())) return false;
        for (Map.Entry<String, JSONArray> e : a.entrySet()) {
            if (!String.valueOf(e.getValue()).equals(String.valueOf(b.get(e.getKey())))) return false;
        }
        return true;
    }

    private final Runnable roomTicker = new Runnable() {
        @Override
        public void run() {
            WzApp.main.removeCallbacks(this);
            if (live != MainActivity.this || isFinishing()) return;
            if ((tab == Tab.ROOMS && page == null) || page != null) {
                if (hasWindowFocus()) loadRooms();
                if (page != null && hasWindowFocus()) loadOffers(page);
                WzApp.main.postDelayed(this, 15000);
            }
        }
    };

    private void loadChangelog(final Game g) {
        if (changelogs.containsKey(g.id)) return;
        changelogs.put(g.id, new JSONArray());
        WzApp.pool.execute(() -> {
            try {
                final JSONArray c = Api.changelog(g.id);
                WzApp.runOnMain(() -> {
                    changelogs.put(g.id, c);
                    if (onPage(g)) render();
                });
            } catch (Exception e) {
                if (!(e instanceof java.io.IOException)) WzApp.reportBug("changelog", e);
                WzApp.runOnMain(() -> changelogs.remove(g.id));
            }
        });
    }

    private void checkLauncherUpdate(final boolean asked) {
        updateCheckedAt = System.currentTimeMillis();
        WzApp.pool.execute(() -> {
            try {
                JSONObject u = Api.launcherUpdates();
                JSONObject latest = u.optJSONObject("latest");
                JSONObject assets = latest != null ? latest.optJSONObject("assets") : null;
                JSONObject a = assets != null ? assets.optJSONObject("android") : null;
                boolean avail = u.optBoolean("update_available") && a != null;
                final JSONArray changes = u.optJSONArray("changes");
                WzApp.runOnMain(() -> {
                    launcherChanges = avail ? changes : null;
                    launcherRelease = avail ? latest : null;
                    launcherAsset = avail ? a : null;
                    showBanner();
                    autoUpdate();
                    if (asked) toast(avail ? Tr.f("Warpzone {0} is available", latest.optString("version"))
                            : Tr.f("Warpzone {0} is the newest", WzApp.app.version));
                });
            } catch (Exception e) {
                if (!(e instanceof java.io.IOException)) WzApp.reportBug("update check", e);
                if (asked) WzApp.runOnMain(() -> toast(Tr.f("Could not check for updates: {0}", e.getMessage())));
            }
        });
    }

    /** Install `key` (a game id) put `pkg` on the device. */
    static void installed(String key, String pkg) {
        MainActivity a = live;
        if (a == null) return;
        Game g = a.game(key);
        if (g != null && g.pkg == null) {
            g.pkg = pkg;
            WzApp.app.prefs.edit().putString("pkg." + g.id, pkg).apply();
        }
        a.render();
    }

    private void toast(String s) {
        Toast.makeText(this, s, Toast.LENGTH_LONG).show();
    }

    private Game game(String id) {
        for (Game g : games) if (g.id.equals(id)) return g;
        return null;
    }

    // ---------------------------------------------------------------- actions

    /** Invite links: warpzone://join/<room>#<secret>, https://<server>/join/<room>#<secret>. */
    private void handle(Intent i) {
        // A build under another application id also takes <its id>.WARP (android/build.sh).
        if (i != null && (WARP_ACTION.equals(i.getAction()) || (getPackageName() + ".WARP").equals(i.getAction()))) {
            warpFromGame(i);
            return;
        }
        Uri u = i != null ? i.getData() : null;
        if (u == null || !Intent.ACTION_VIEW.equals(i.getAction())) return;
        i.setData(null);
        List<String> seg = u.getPathSegments();
        String room = null;
        if ("warpzone".equals(u.getScheme()) && "join".equals(u.getHost()) && !seg.isEmpty()) room = seg.get(0);
        else if (seg.size() >= 2 && seg.get(0).equals("join")) room = seg.get(1);
        if (room == null || !room.matches("[A-Za-z0-9]{1,16}")) return;
        openInvite(room, u.getFragment(), u.toString());
    }

    /** A game switches to another (2026-11-29, crates/kit/src/warp_android.rs). */
    static final String WARP_ACTION = "gg.warpzone.launcher.WARP";

    /** The switch waiting for its target's install: game id and arguments. */
    private String warpAfterInstall;
    private List<String> warpArgs;

    /**
     * A game's switch (wz_warp_switch on Android): start the hand-off's target
     * with `--warpzone-warp --warpzone-handoff-json=<json>`, installing it first
     * when it is not here yet. Every game a player can reach here is a
     * Warpzone game, so the hand-off holds nothing another app should not see.
     */
    private void warpFromGame(Intent i) {
        String json = i.getStringExtra("warpzone.handoff");
        // Handled once, also when the activity is created anew.
        i.setAction(Intent.ACTION_MAIN);
        i.removeExtra("warpzone.handoff");
        JSONObject h;
        try {
            h = new JSONObject(json != null ? json : "");
        } catch (Exception e) {
            toast(Tr.t("Switch: no hand-off"));
            return;
        }
        String to = h.optString("to");
        Game g = game(to);
        if (g == null) {
            toast(to.isEmpty() ? Tr.t("That game has no Android version yet") : Tr.f("{0} has no Android version yet", to));
            return;
        }
        List<String> args = new ArrayList<>();
        args.add("--warpzone-warp");
        args.add("--warpzone-handoff-json=" + h.toString());
        if (g.installed() != null) {
            play(g, args);
            return;
        }
        page = g;
        render();
        if (g.asset() == null) {
            toast(Tr.f("{0} cannot be installed on this device", g.name));
            return;
        }
        warpAfterInstall = g.id;
        warpArgs = args;
        toast(Tr.f("Installing {0} for the switch…", g.name));
        install(g);
    }

    private void openInvite(final String room, final String secret, final String link) {
        toast(Tr.t("Opening the invite…"));
        WzApp.pool.execute(() -> {
            try {
                final JSONObject info = Api.room(room, secret);
                WzApp.runOnMain(() -> {
                    Game g = game(info.optString("game"));
                    if (g == null) {
                        toast(Tr.f("{0} has no Android version yet", info.optString("game")));
                        return;
                    }
                    play(g, g.args("join", link));
                });
            } catch (Exception e) {
                WzApp.runOnMain(() -> toast(Tr.f("Invite: {0}", e.getMessage())));
            }
        });
    }

    private void joinCode(String input) {
        input = input.trim();
        if (input.contains("/join/")) {
            Intent i = new Intent(Intent.ACTION_VIEW, Uri.parse(input));
            handle(i);
            return;
        }
        final String code = input.replaceAll("[\\s-]", "").toUpperCase();
        if (!code.matches("[A-Z0-9]{6}")) {
            toast(Tr.t("A code has 6 letters and digits"));
            return;
        }
        final List<Game> have = new ArrayList<>();
        for (Game g : games) if (g.installed() != null) have.add(g);
        if (have.isEmpty()) {
            toast(Tr.t("Install a game first: the game itself joins with the code"));
            return;
        }
        if (have.size() == 1) {
            play(have.get(0), Arrays.asList("--warpzone-code", code));
            return;
        }
        String[] names = new String[have.size()];
        for (int k = 0; k < names.length; k++) names[k] = have.get(k).name;
        new AlertDialog.Builder(this).setTitle(Tr.t("Which game is the code for?"))
                .setItems(names, (d, w) -> play(have.get(w), Arrays.asList("--warpzone-code", code))).show();
    }

    private void joinRoom(Game g, JSONObject r) {
        final List<String> args = g.args("join", r.optString("id"));
        if ("code".equals(r.optString("entry"))) {
            final EditText f = Ui.field(Tr.t("Code, e.g. K7QM3X"), false);
            new AlertDialog.Builder(this).setTitle(r.optString("name")).setMessage(Tr.t("This room wants its code."))
                    .setView(f).setPositiveButton(Tr.t("Join"), (d, w) -> {
                        List<String> a = new ArrayList<>(args);
                        a.add("--warpzone-code");
                        a.add(f.getText().toString().replaceAll("[\\s-]", "").toUpperCase());
                        play(g, a);
                    }).setNeutralButton(Tr.t("🎮 Buttons"), (d, w) -> PadCode.enter(this, PadCode.ROOM, k -> {
                        List<String> a = new ArrayList<>(args);
                        a.add("--warpzone-code");
                        a.add(k);
                        play(g, a);
                    })).setNegativeButton(Tr.t("Cancel"), null).show();
            return;
        }
        play(g, args);
    }

    private void play(Game g, List<String> args) {
        if (g.installed() == null) {
            toast(Tr.f("Install {0} first", g.name));
            page = g;
            render();
            return;
        }
        Intent i = g.startIntent(args);
        if (i == null) {
            toast(Tr.f("{0} cannot be started", g.name));
            return;
        }
        try {
            startActivity(i);
            g.started(i);
        } catch (Exception e) {
            toast(g.name + ": " + e.getMessage());
            WzApp.reportBug("start game", e);
        }
    }

    private boolean mayInstall() {
        if (getPackageManager().canRequestPackageInstalls()) return true;
        new AlertDialog.Builder(this).setTitle(Tr.t("Allow installing games"))
                .setMessage(Tr.t("Android asks once: let Warpzone install the games it downloads. Every install still asks you to confirm."))
                .setPositiveButton(Tr.t("Open settings"), (d, w) -> startActivity(new Intent(
                        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + getPackageName()))))
                .setNegativeButton(Tr.t("Not now"), null).show();
        return false;
    }

    private void install(final Game g) {
        install(g, false);
    }

    /** `auto`: an automatic update — no questions, and it only replaces the game while the launcher is in front. */
    private void install(final Game g, final boolean auto) {
        if (g.busy != null || g.asset() == null) return;
        if (auto ? !getPackageManager().canRequestPackageInstalls() : !mayInstall()) return;
        g.busy = Tr.t("Starting…");
        g.progress = -1;
        render();
        // A reload of the library (on return from Android's confirm dialog)
        // replaces the Game objects: follow the current one by id.
        Installer.install(this, g.id, g.name, g.release, g.asset(), false, g.declaredPkg(), auto, new Installer.Listener() {
            private Game now() {
                Game c = game(g.id);
                return c != null ? c : g;
            }

            @Override
            public void progress(String what, int pct) {
                Game c = now();
                c.busy = what;
                c.progress = pct;
                showBusy(c);
            }

            @Override
            public void done(String error) {
                Game c = now();
                c.busy = null;
                c.progress = -1;
                if (error == null && c.pkg == null) {
                    c.pkg = Installer.packages.get(c.id);
                    if (c.pkg != null) WzApp.app.prefs.edit().putString("pkg." + c.id, c.pkg).apply();
                }
                if (error != null && auto) autoFailed.add(c.id);
                if (error != null && !(auto && error.equals(Tr.t("Install cancelled")))) toast(error);
                render();
                if (c.id.equals(warpAfterInstall)) {
                    List<String> a = warpArgs;
                    warpAfterInstall = null;
                    warpArgs = null;
                    if (error == null && c.installed() != null) play(c, a);
                }
                autoUpdate();
            }
        });
    }

    private void updateLauncher() {
        updateLauncher(false);
    }

    private void updateLauncher(final boolean auto) {
        if (launcherBusy != null || launcherAsset == null) return;
        if (auto ? !getPackageManager().canRequestPackageInstalls() : !mayInstall()) return;
        launcherBusy = Tr.t("Starting…");
        showBanner();
        Installer.install(this, "launcher", "Warpzone", launcherRelease, launcherAsset, true, null, auto, new Installer.Listener() {
            @Override
            public void progress(String what, int pct) {
                launcherBusy = what + (pct >= 0 ? " " + pct + "%" : "");
                showBanner();
            }

            @Override
            public void done(String error) {
                launcherBusy = null;
                if (error != null && auto) autoFailed.add("launcher");
                if (error != null && !(auto && error.equals(Tr.t("Install cancelled")))) toast(error);
                showBanner();
            }
        });
    }

    /** Updates that failed or were cancelled this session: not tried again by themselves. */
    private final java.util.Set<String> autoFailed = new java.util.HashSet<>();

    static boolean autoUpdates() {
        return WzApp.playerPrefs().getBoolean("auto_update", false);
    }

    static boolean autoUpdatesWifiOnly() {
        return WzApp.playerPrefs().getBoolean("auto_update_wifi", true);
    }

    /** On Wi-Fi or Ethernet (not a phone's mobile data, not a hotspot that says it is metered). */
    private boolean onWifi() {
        android.net.ConnectivityManager cm = (android.net.ConnectivityManager) getSystemService(CONNECTIVITY_SERVICE);
        if (cm == null) return false;
        android.net.NetworkCapabilities c = cm.getNetworkCapabilities(cm.getActiveNetwork());
        return c != null && !cm.isActiveNetworkMetered()
                && (c.hasTransport(android.net.NetworkCapabilities.TRANSPORT_WIFI)
                        || c.hasTransport(android.net.NetworkCapabilities.TRANSPORT_ETHERNET));
    }

    /**
     * Updates by themselves, as on the desktop (2026-11-07): one installed
     * game after the other, then the launcher. They download whenever the list
     * says there is one (on Wi-Fi only, if so set) and install while the
     * launcher is in front; Android 12+ updates them without a dialog.
     */
    private void autoUpdate() {
        if (!autoUpdates() || !getPackageManager().canRequestPackageInstalls()) return;
        if (autoUpdatesWifiOnly() && !onWifi()) return;
        for (Game g : games) if (g.busy != null) return;
        if (launcherBusy != null) return;
        // The game played last first (2026-11-29), then in the library's order.
        // Only what a Warpzone launcher installed: a copy from GitHub or a store
        // updates itself (0.3.97), as on the desktop only the launcher's folder does.
        Game next = null;
        for (Game g : games)
            if (g.updateAvailable() && !autoFailed.contains(g.id) && g.ours() && (next == null || g.lastStarted() > next.lastStarted())) next = g;
        if (next != null) {
            install(next, true);
            return;
        }
        if (launcherAsset != null && !autoFailed.contains("launcher")) updateLauncher(true);
    }

    private void open(String url) {
        try {
            startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)));
        } catch (Exception e) {
            toast(Tr.f("No app to open {0}", url));
        }
    }

    // ---------------------------------------------------------------- rendering

    private void showBanner() {
        banner.removeAllViews();
        if (launcherAsset == null) {
            banner.setVisibility(View.GONE);
            return;
        }
        banner.setVisibility(View.VISIBLE);
        String v = launcherRelease.optString("version");
        TextView bt = Ui.text(launcherBusy != null ? launcherBusy : Tr.f("Warpzone {0} is available", v), 14, Ui.TEXT);
        bt.setOnClickListener(x -> Installer.reconfirm(this, "launcher"));
        banner.addView(bt, Ui.weight(1));
        if (launcherChanges != null && launcherChanges.length() > 0 && launcherBusy == null) {
            Ui.add(banner, Ui.button(Tr.t("What's new"), false, x -> launcherNotes()), Ui.wrap(), 8, 0);
        }
        TextView b = Ui.button(Tr.t("Update"), true, x -> updateLauncher());
        Ui.enable(b, launcherBusy == null);
        banner.addView(b, Ui.wrap());
    }

    /** The notes of the launcher versions an update brings, newest first. */
    private void launcherNotes() {
        android.text.SpannableStringBuilder sb = new android.text.SpannableStringBuilder();
        for (int i = 0; launcherChanges != null && i < launcherChanges.length(); i++) {
            JSONObject e = launcherChanges.optJSONObject(i);
            if (e == null) continue;
            if (sb.length() > 0) sb.append("\n\n");
            int at = sb.length();
            sb.append("Warpzone ").append(e.optString("version"));
            sb.setSpan(new android.text.style.StyleSpan(Typeface.BOLD), at, sb.length(), 0);
            sb.append("\n").append(Util.rich(Game.text(e, "notes")));
        }
        new android.app.AlertDialog.Builder(this).setTitle(Tr.t("What's new")).setMessage(sb)
                .setPositiveButton(Tr.t("Update"), (d, w) -> updateLauncher()).setNegativeButton(Tr.t("Later"), null).show();
    }

    private void renderTabs() {
        tabBar.removeAllViews();
        for (final Tab t : Tab.values()) {
            boolean on = t == tab && (page == null || t == Tab.LIBRARY);
            TextView b = Ui.text(Tr.t(t.label), 15, on ? Color.WHITE : 0xff8c8caa);
            b.setGravity(Gravity.CENTER);
            b.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
            b.setPadding(0, Ui.dp(11), 0, Ui.dp(11));
            b.setBackground(Ui.pressable(Ui.round(on ? Ui.ACCENT : 0x00000000, 10, 0), 10));
            b.setClickable(true);
            b.setFocusable(true);
            b.setOnClickListener(v -> {
                if (tab == t && page == null) {
                    if (scroll != null) scroll.smoothScrollTo(0, 0);
                    return;
                }
                tab = t;
                page = null;
                render();
            });
            LinearLayout.LayoutParams lp = Ui.weight(1);
            lp.leftMargin = lp.rightMargin = Ui.dp(3);
            tabBar.addView(b, lp);
        }
    }

    /** Log the device key in (in the background) to learn its player name. */
    private void login() {
        WzApp.pool.execute(() -> {
            try {
                Api.login();
            } catch (Exception e) {
                if (!(e instanceof java.io.IOException)) WzApp.reportBug("login", e);
            }
            WzApp.runOnMain(this::renderIfIdle);
        });
    }

    /** Claim a name or redeem a link code (Settings), in the background. */
    private void account(final boolean link, final String input) {
        if (accountBusy != null || input.trim().isEmpty()) return;
        accountBusy = link ? Tr.t("Linking…") : Tr.t("Choosing…");
        render();
        WzApp.pool.execute(() -> {
            String err = null;
            try {
                if (link) Api.link(input);
                else Api.register(input.trim());
            } catch (Api.HttpError e) {
                err = e.getMessage();
            } catch (java.io.IOException e) {
                err = Tr.t("Cannot reach the server");
            } catch (Exception e) {
                err = e.getMessage();
                WzApp.reportBug(link ? "link device" : "choose name", e);
            }
            final String error = err;
            WzApp.runOnMain(() -> {
                accountBusy = null;
                if (error != null) toast(error);
                else {
                    nameInput = linkInput = "";
                    toast(Tr.f("Playing as {0}", Api.account.optString("username")));
                }
                render();
            });
        });
    }

    /** Another name for the current player (Settings), in the background. */
    private void rename(final String input) {
        if (accountBusy != null || input.trim().isEmpty()) return;
        accountBusy = Tr.t("Renaming…");
        render();
        WzApp.pool.execute(() -> {
            String err = null;
            try {
                Api.rename(input.trim());
            } catch (Api.HttpError e) {
                err = e.status == 404 ? Tr.t("This server cannot rename players yet") : e.getMessage();
            } catch (java.io.IOException e) {
                err = Tr.t("Cannot reach the server");
            } catch (Exception e) {
                err = e.getMessage();
                WzApp.reportBug("rename", e);
            }
            final String error = err;
            WzApp.runOnMain(() -> {
                accountBusy = null;
                if (error != null) toast(error);
                else {
                    renameInput = "";
                    toast(Tr.f("Playing as {0}", Api.account.optString("username")));
                }
                render();
            });
        });
    }

    /**
     * Another player on this device: a shelved one (its public key) or, with
     * null, a new one that then chooses a name or links. The current player stays
     * on the device and can be switched back to.
     */
    private void switchPlayer(final String publicHex) {
        if (accountBusy != null) return;
        accountBusy = Tr.t("Switching…");
        render();
        final String serverBefore = WzApp.server();
        WzApp.pool.execute(() -> {
            String err = null;
            try {
                Identity.switchTo(publicHex);
                Api.serverChanged();
                Api.login();
            } catch (java.io.IOException e) {
                err = e instanceof Api.HttpError ? e.getMessage() : Tr.t("Switched; cannot reach the server right now");
            } catch (Exception e) {
                err = e.getMessage();
                WzApp.reportBug("switch player", e);
            }
            final String error = err;
            WzApp.runOnMain(() -> {
                accountBusy = null;
                linkCode = null;
                nameInput = linkInput = renameInput = "";
                // Every setting is the player's own (2026-11-07), the server too.
                if (!WzApp.server().equals(serverBefore)) {
                    games.clear();
                    rooms.clear();
                    changelogs.clear();
                    loaded = false;
                    loadGames();
                }
                if (error != null) toast(error);
                else if (Api.account != null) toast(Tr.f("Playing as {0}", Api.account.optString("username")));
                render();
            });
        });
    }

    /** The header's player menu: the other players of this device, one tap each. */
    private void playerMenu(View anchor) {
        android.widget.PopupMenu m = new android.widget.PopupMenu(this, anchor);
        final java.util.List<String[]> others = Identity.shelved();
        for (int i = 0; i < others.size(); i++) m.getMenu().add(0, i, i, others.get(i)[1]);
        m.getMenu().add(0, others.size(), others.size(), Tr.t("Players…"));
        m.setOnMenuItemClickListener(item -> {
            int i = item.getItemId();
            if (i < others.size()) switchPlayer(others.get(i)[0]);
            else {
                tab = Tab.SETTINGS;
                page = null;
                render();
            }
            return true;
        });
        m.show();
    }

    /** Unlink this device from its player, after asking (the only device: offer deleting instead). */
    private void askUnlink(final String name) {
        if (accountBusy != null) return;
        accountBusy = "…";
        render();
        WzApp.pool.execute(() -> {
            int n = -1;
            String err = null;
            try {
                n = Api.deviceCount();
            } catch (java.io.IOException e) {
                err = e instanceof Api.HttpError ? e.getMessage() : Tr.t("Cannot reach the server");
            } catch (Exception e) {
                err = e.getMessage();
                WzApp.reportBug("device count", e);
            }
            final int devices = n;
            final String error = err;
            WzApp.runOnMain(() -> {
                accountBusy = null;
                render();
                if (error != null) {
                    toast(error);
                } else if (devices <= 1) {
                    new AlertDialog.Builder(this).setTitle(Tr.f("Unlink {0}?", name))
                            .setMessage(Tr.f("This is the only device that plays as {0}: unlinking would lose the player. Delete it instead, or link another device first.", name))
                            .setPositiveButton(Tr.t("OK"), null).show();
                } else {
                    new AlertDialog.Builder(this).setTitle(Tr.f("Unlink {0}?", name))
                            .setMessage(Tr.n(devices - 1,
                                    "This device stops playing as {1}. The player stays on its {0} other device; a link code from there brings it back here. Then choose a new player or link another one.",
                                    "This device stops playing as {1}. The player stays on its {0} other devices; a link code from there brings it back here. Then choose a new player or link another one.",
                                    name))
                            .setPositiveButton(Tr.t("Unlink"), (d, w) -> accountAction(true, name))
                            .setNegativeButton(Tr.t("Cancel"), null).show();
                }
            });
        });
    }

    private void askDelete(final String name) {
        if (accountBusy != null) return;
        new AlertDialog.Builder(this).setTitle(Tr.f("Delete {0}?", name))
                .setMessage(Tr.f("Delete {0}, its ratings, scores and friends for good — on every device? This cannot be undone. To only stop playing as {0} here, unlink this device instead.", name))
                .setPositiveButton(Tr.t("Delete"), (d, w) -> accountAction(false, name))
                .setNegativeButton(Tr.t("Cancel"), null).show();
    }

    /** Unlink this device (true) or delete the player (false), in the background. */
    private void accountAction(final boolean unlink, final String name) {
        if (accountBusy != null) return;
        accountBusy = unlink ? Tr.t("Unlinking…") : Tr.t("Deleting…");
        render();
        WzApp.pool.execute(() -> {
            String err = null;
            try {
                if (unlink) Api.unlinkThisDevice();
                else Api.deleteAccount();
                try {
                    Api.login();
                } catch (Exception ignored) {
                    // Done on the server; the next login catches up.
                }
            } catch (java.io.IOException e) {
                err = e instanceof Api.HttpError ? e.getMessage() : Tr.t("Cannot reach the server");
            } catch (Exception e) {
                err = e.getMessage();
                WzApp.reportBug(unlink ? "unlink device" : "delete player", e);
            }
            final String error = err;
            WzApp.runOnMain(() -> {
                accountBusy = null;
                linkCode = null;
                renameInput = "";
                if (error != null) toast(error);
                else toast(unlink ? Tr.f("This device no longer plays as {0}", name) : Tr.f("{0} deleted", name));
                render();
            });
        });
    }

    /** Remove a shelved player from this device, after asking. */
    private void askForget(final String publicHex, final String name) {
        if (accountBusy != null) return;
        new AlertDialog.Builder(this).setTitle(Tr.f("Remove {0} from this device?", name))
                .setMessage(Tr.t("The player stays on its other devices; a link code from there brings it back here. If this is its only device, it is lost."))
                .setPositiveButton(Tr.t("Remove"), (d, w) -> {
                    Identity.forget(publicHex);
                    toast(Tr.f("{0} removed from this device", name));
                    render();
                })
                .setNegativeButton(Tr.t("Cancel"), null).show();
    }

    private void getLinkCode() {
        if (accountBusy != null) return;
        accountBusy = "…";
        render();
        WzApp.pool.execute(() -> {
            String code = null, err = null;
            try {
                code = Api.linkCode();
            } catch (java.io.IOException e) {
                err = e instanceof Api.HttpError ? e.getMessage() : Tr.t("Cannot reach the server");
            } catch (Exception e) {
                err = e.getMessage();
                WzApp.reportBug("link code", e);
            }
            final String c = code, error = err;
            WzApp.runOnMain(() -> {
                accountBusy = null;
                linkCode = c;
                if (error != null) toast(error);
                render();
            });
        });
    }

    void render() {
        if (isFinishing()) return;
        Ui.ctx = this;
        // The player's language (2026-12-06): a change in Settings or a player switch shows at once.
        Tr.follow();
        JSONObject acc = Api.account;
        // The library's banner asks for the name itself: no second link up here then.
        boolean banner = acc == null && Api.loggedIn && page == null && (tab == Tab.LIBRARY || tab == Tab.SETTINGS);
        // Offline the name is the one the last login left (2026-12-11), so the
        // player menu works there too.
        String name = Identity.currentName();
        boolean others = name != null && !Identity.shelved().isEmpty();
        who.setText(name != null ? "👤 " + name + (others ? " ▾" : "") : Api.loggedIn && !banner ? Tr.t("Choose a player name") : "");
        who.setTextColor(name != null ? Ui.TEXT : Ui.ACCENT);
        // Without a player name there is nobody to be online yet: only "offline" is worth saying.
        status.setText(online ? (acc != null ? Tr.t("online") : "") : Tr.t("offline"));
        status.setTextColor(online ? Ui.OK : Ui.WARN);
        showBanner();
        renderTabs();
        String key = page != null ? "game:" + page.id : tab.name();
        if (scroll != null) scrollPos.put(shown, scroll.getScrollY());
        boolean same = key.equals(shown);
        shown = key;
        tiles.clear();
        pageBusy = null;
        pageBar = null;

        LinearLayout body = Ui.column();
        int pad = Ui.dp(wide() ? 22 : 14);
        body.setPadding(pad, Ui.dp(14), pad, Ui.dp(24));
        // Settings and feedback are forms: on a wide tablet they keep a readable width,
        // so a switch stays near its label.
        int wdp = getResources().getConfiguration().screenWidthDp;
        if (page == null && (tab == Tab.SETTINGS || tab == Tab.FEEDBACK) && wdp > 1000)
            body.setPadding(pad, Ui.dp(14), Ui.dp(wdp - 920), Ui.dp(24));
        if (page != null) gamePage(body, page);
        else if (tab == Tab.LIBRARY) library(body);
        else if (tab == Tab.ROOMS) roomsPage(body);
        else if (tab == Tab.SCORES) scoresPage(body);
        else if (tab == Tab.FEEDBACK) feedbackPage(body);
        else settingsPage(body);

        FrameLayout.LayoutParams blp = new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT);
        if (same && scroll != null && scroll.getParent() == content) {
            // The same page with new data: swap the body inside the scroll view
            // in place, so it neither blinks nor jumps to the top for a frame.
            // The D-pad focus stays on the same control (by its place among the focusables).
            View focused = getCurrentFocus();
            int fi = -1;
            if (focused != null && scroll.getChildCount() > 0) {
                fi = scroll.getChildAt(0).getFocusables(View.FOCUS_FORWARD).indexOf(focused);
            }
            scroll.removeAllViews();
            scroll.addView(body, blp);
            if (fi >= 0) {
                java.util.ArrayList<View> now = body.getFocusables(View.FOCUS_FORWARD);
                if (fi < now.size()) now.get(fi).requestFocus();
            }
        } else {
            scroll = new ScrollView(this);
            scroll.setFillViewport(true);
            scroll.addView(body, blp);
            content.removeAllViews();
            content.addView(scroll);
            final Integer y = page == null ? scrollPos.get(key) : null;
            if (y != null && y > 0) scroll.post(() -> scroll.scrollTo(0, y));
        }
        // A new page under the D-pad (a tile opened, a tab changed): the focus goes to the
        // page's main control, not to whatever Android finds first (the header).
        // Also when the focus sits on the player name in the header (where Android puts it
        // when the window gets the focus before the games are there).
        if (!content.isInTouchMode()) content.post(() -> focusPage(!same));
        WzApp.main.removeCallbacks(roomTicker);
        if (page != null || tab == Tab.ROOMS) WzApp.main.postDelayed(roomTicker, 15000);
    }

    /** Under the D-pad, put the focus on the page's main control (its default) when it has none. */
    private void focusPage(boolean newPage) {
        if (content == null || content.isInTouchMode() || scroll == null || scroll.getChildCount() == 0) return;
        // The page as it is now: new data may have swapped its body in the meantime.
        View f = getCurrentFocus();
        if (f == null || f == who || (newPage && !isInside(f, content))) {
            ViewGroup now = (ViewGroup) scroll.getChildAt(0);
            if (!now.restoreDefaultFocus()) now.requestFocus(View.FOCUS_DOWN);
        }
    }

    @Override
    public void onWindowFocusChanged(boolean has) {
        super.onWindowFocusChanged(has);
        // Android focuses the first control of the window (the header) when it gets the focus.
        if (has && content != null) content.post(() -> focusPage(false));
    }

    /** A D-pad or gamepad button was pressed in this run. */
    private static boolean padUsed;

    @Override
    public boolean dispatchKeyEvent(KeyEvent e) {
        int k = e.getKeyCode();
        if (KeyEvent.isGamepadButton(k) || (k >= KeyEvent.KEYCODE_DPAD_UP && k <= KeyEvent.KEYCODE_DPAD_CENTER)) padUsed = true;
        return super.dispatchKeyEvent(e);
    }

    /** Is a gamepad there (connected, or its buttons used): then controller-button codes make sense. */
    static boolean padConnected() {
        if (padUsed) return true;
        for (int id : android.view.InputDevice.getDeviceIds()) {
            android.view.InputDevice d = android.view.InputDevice.getDevice(id);
            if (d != null && (d.getSources() & android.view.InputDevice.SOURCE_GAMEPAD) == android.view.InputDevice.SOURCE_GAMEPAD) return true;
        }
        return false;
    }

    private static boolean isInside(View v, View parent) {
        for (android.view.ViewParent p = v.getParent(); p != null; p = p.getParent()) if (p == parent) return true;
        return false;
    }

    /** Re-render for new data, but not under the player's typing (the data shows next time). */
    private void renderIfIdle() {
        if (getCurrentFocus() instanceof EditText) return;
        render();
    }

    private boolean wide() {
        return getResources().getConfiguration().screenWidthDp >= 600;
    }

    private LinearLayout header(LinearLayout body, String title, boolean refresh) {
        LinearLayout h = Ui.row();
        h.addView(Ui.heading(title), Ui.weight(1));
        if (refresh) {
            TextView r = Ui.smallButton(loading || roomsLoading ? "…" : Tr.t("Refresh"), v -> {
                loadGames();
                render();
            });
            // Centred on the heading's text, not on its bottom padding.
            LinearLayout.LayoutParams lp = Ui.wrap();
            lp.bottomMargin = Ui.dp(6);
            h.addView(r, lp);
        }
        body.addView(h, Ui.fill());
        return h;
    }

    /** The library shows only the installed games (2026-11-07), a toggle beside Refresh and in Settings. */
    static boolean hideMissing() {
        return WzApp.playerPrefs().getBoolean("hide_missing", false);
    }

    private void library(LinearLayout body) {
        LinearLayout lh = header(body, Tr.t("Library"), true);
        boolean hide = hideMissing();
        int have = 0;
        for (Game g : games) if (g.installed() != null) have++;
        final List<Game> games = new ArrayList<>();
        for (Game g : this.games) if (!hide || g.installed() != null || g.busy != null) games.add(g);
        if (have > 0 || hide) {
            TextView f = Ui.smallButton(hide ? Tr.t("Show all games") : Tr.t("Installed only"), v -> {
                WzApp.playerPrefs().edit().putBoolean("hide_missing", !hideMissing()).apply();
                render();
            });
            LinearLayout.LayoutParams flp = Ui.wrap();
            flp.bottomMargin = Ui.dp(6);
            flp.rightMargin = Ui.dp(8);
            lh.addView(f, 1, flp);
        }
        if (Api.account == null && Api.loggedIn) {
            // A new player: the name first, so rooms and friends know who they are.
            LinearLayout c = Ui.column();
            c.setBackground(Ui.round(Ui.PANEL, 12, Ui.ACCENT));
            c.setPadding(Ui.dp(16), Ui.dp(12), Ui.dp(16), Ui.dp(12));
            LinearLayout r = Ui.row();
            r.setGravity(Gravity.CENTER_VERTICAL);
            Ui.add(r, Ui.text(Tr.t("Choose a player name to play online, join friends and keep your progress. No password, no e-mail."), 15, Ui.TEXT), Ui.weight(1), 12, 0);
            r.addView(Ui.button(Tr.t("Choose a name"), true, v -> {
                tab = Tab.SETTINGS;
                page = null;
                render();
            }), Ui.wrap());
            c.addView(r, Ui.fill());
            Ui.add(body, c, Ui.fill(), 0, 14);
        }
        if (games.isEmpty() && !this.games.isEmpty()) {
            body.addView(Ui.text(Tr.t("No game is installed yet. “Show all games” lists the ones to install."), 15, Ui.MUTED), Ui.fill());
            return;
        }
        if (games.isEmpty()) {
            String msg = !loaded || loading ? Tr.t("Loading the games…")
                    : loadError != null ? Tr.f("Cannot reach {0} — check the connection, then Refresh.", WzApp.server())
                            : Tr.t("No game has an Android version yet.");
            body.addView(Ui.text(msg, 15, Ui.MUTED), Ui.fill());
            return;
        }
        int width = getResources().getConfiguration().screenWidthDp - (wide() ? 44 : 28);
        int cols = Math.max(2, Math.min(8, (width + 12) / 172));
        // A few games on a tablet: bigger tiles across the width, not a strip at the left.
        cols = Math.max(2, Math.min(cols, games.size()));
        // As on the Deck: a whole row of tiles fits on the screen (landscape phones).
        int rowSpace = getResources().getConfiguration().screenHeightDp - 190;
        int maxTile = Math.max(90, rowSpace * 2 / 3);
        while (cols < 10 && (width - 12 * (cols - 1)) / cols > maxTile) cols++;
        LinearLayout row = null;
        for (int i = 0; i < games.size(); i++) {
            if (i % cols == 0) {
                row = Ui.row();
                row.setGravity(Gravity.TOP);
                body.addView(row, Ui.fill());
            }
            final Game g = games.get(i);
            TileView t = new TileView(this, g);
            tiles.put(g.id, t);
            badge(t, g);
            t.setOnClickListener(v -> choose(g));
            // The first D-pad press lands on the first game, not on Refresh.
            if (i == 0) t.setFocusedByDefault(true);
            // The game page is always one step away: a long press (Y on a controller).
            t.setOnLongClickListener(v -> {
                openPage(g);
                return true;
            });
            Ui.add(row, t, Ui.weight(1), i % cols == cols - 1 ? 0 : 12, 12);
        }
        int rest = games.size() % cols;
        for (int k = 0; rest > 0 && k < cols - rest; k++) {
            Ui.add(row, new View(this), Ui.weight(1), k == cols - rest - 1 ? 0 : 12, 12);
        }
        TextView legend = Ui.text(Tr.t("On each tile: players on one screen (controller) and online (globe); red icons mark Warpzone features the game does not have yet (a game's page lists them)."), 13, Ui.DIM);
        legend.setPadding(0, Ui.dp(6), 0, 0);
        body.addView(legend, Ui.fill());
        // The host only: a private server's access path is nothing to show.
        String host = android.net.Uri.parse(WzApp.server()).getHost();
        TextView note = Ui.text(host != null && host.endsWith("warpzone.gg")
                ? Tr.t("Only games with an Android version are shown here. The Warpzone launcher for Windows, Linux and Steam Deck has all of them (warpzone.gg).")
                : Tr.t("Only games with an Android version are shown here. The Warpzone launcher for Windows, Linux and Steam Deck has all of them."), 13, Ui.DIM);
        note.setPadding(0, Ui.dp(10), 0, 0);
        body.addView(note, Ui.fill());
    }

    // ------------------------------------------------ choosing and starting

    private static final List<String> WARP = java.util.Collections.singletonList("--warpzone-warp");

    /** Settings → Library: what choosing a tile does ("details", "play", "warp"). */
    static String tileAction() {
        String a = WzApp.playerPrefs().getString("tile_action", "details");
        return a.equals("play") || a.equals("warp") ? a : "details";
    }

    /** Settings → Library: Play starts games that have warp mode in warp mode. */
    static boolean warpByDefault() {
        return WzApp.playerPrefs().getBoolean("warp_by_default", false);
    }

    private static final List<String> VANILLA = java.util.Collections.singletonList("--warpzone-vanilla");

    /** Vanilla mode (2026-11-19, `[features] vanilla = true`): the game as the original looked. */
    private static boolean hasVanilla(Game g) {
        JSONObject f = g.d.optJSONObject("features");
        return g.installed() != null && f != null && f.optBoolean("vanilla", false);
    }

    private static boolean warps(Game g) {
        return g.installed() != null && Features.supports(g.d, "warp");
    }

    private void openPage(Game g) {
        page = g;
        render();
    }

    /** A tile was chosen: its page, or a start (only of an installed game; anything else needs the page). */
    private void choose(Game g) {
        String a = tileAction();
        // An update on its way does not hold the game back (2026-11-29): the installed version starts.
        if (a.equals("details") || g.installed() == null) openPage(g);
        else if (a.equals("warp") && warps(g)) play(g, WARP);
        // Play on a tile starts with the menus, also when Play warps by default
        // (2026-11-30): ⚡ Warp is the tile choice for that.
        else play(g, null);
    }

    /** Play: in warp mode when the player starts games that way and the game has it. */
    private void startDefault(Game g) {
        play(g, warpByDefault() && warps(g) ? WARP : null);
    }

    private void badge(TileView t, Game g) {
        if (g.busy != null) t.setBadge(g.progress >= 0 ? g.progress + "%" : Tr.t("Installing"), Ui.ACCENT2);
        else if (g.installed() == null) {
            // "Not installed" on every tile says nothing: then only "Coming soon" is worth a chip.
            boolean any = false;
            for (Game o : games) if (o.installed() != null) any = true;
            t.setBadge(g.asset() == null ? Tr.t("Coming soon") : any ? Tr.t("Not installed") : null, Ui.MUTED);
        } else if (g.updateAvailable()) t.setBadge(Tr.t("Update"), Ui.WARN);
        else t.setBadge(null, 0);
    }

    /** Progress without rebuilding the page (keeps scroll and input). */
    private void showBusy(Game g) {
        TileView t = tiles.get(g.id);
        if (t != null) badge(t, g);
        if (onPage(g) && pageBusy != null) {
            pageBusy.setText(g.busy);
            pageBar.setIndeterminate(g.progress < 0);
            if (g.progress >= 0) pageBar.setProgress(g.progress);
        }
    }

    // ------------------------------------------------ game files from another device

    /** Offers of the player's other devices, per game, and when they were asked for. */
    private final Map<String, JSONArray> offers = new HashMap<>();
    private final Map<String, Long> offersAt = new HashMap<>();
    /** "<game>/<data id>" being received → what to show. */
    private final Map<String, String> receiving = new HashMap<>();

    private void loadOffers(final Game g) {
        if (Api.account == null || g.data().length() == 0) return;
        Long at = offersAt.get(g.id);
        if (at != null && System.currentTimeMillis() - at < 5000) return;
        offersAt.put(g.id, System.currentTimeMillis());
        WzApp.pool.execute(() -> {
            try {
                final JSONArray o = Api.transfers(g.id);
                WzApp.runOnMain(() -> {
                    JSONArray was = offers.put(g.id, o);
                    if (onPage(g) && (was == null || !was.toString().equals(o.toString()))) renderIfIdle();
                });
            } catch (Exception e) {
                if (!(e instanceof java.io.IOException)) WzApp.reportBug("transfer offers", e);
            }
        });
    }

    /**
     * Files received earlier that the game's descriptor now copies more of
     * (2026-12-13): "<game>/<data id>\n<copy list>" → the copy lines nothing received
     * matches (empty: complete; absent: not looked at yet; null: cannot tell).
     */
    private final Map<String, java.util.List<String>> missingOf = new HashMap<>();
    /** "<game>/<data id>" → when this phone last asked its other devices for them. */
    private final Map<String, Long> wantedAt = new HashMap<>();
    /** Offers fetched by themselves for missing files (each once). */
    private final java.util.Set<String> autoFetched = new java.util.HashSet<>();

    /** The requirement's copy list, as noted with what was received. */
    private static String copyKey(Game g, String data) {
        JSONArray ds = g.data();
        for (int i = 0; i < ds.length(); i++) {
            JSONObject d = ds.optJSONObject(i);
            if (d != null && data.equals(d.optString("id"))) {
                JSONArray c = d.optJSONArray("copy");
                return c == null ? "" : c.toString();
            }
        }
        return "";
    }

    /**
     * The files of `d` received earlier lack some the game copies now, and
     * were received with another copy list: the copy lines missing, else null.
     * Looked at once per page (in the background); a hit asks the other
     * devices for them (they offer them again by themselves) and takes their
     * offer as soon as it shows up.
     */
    private java.util.List<String> staleFiles(final Game g, final JSONObject d, final String rk) {
        final String copy = copyKey(g, d.optString("id"));
        if (copy.equals(WzApp.app.prefs.getString("receivedcopy." + rk, null))) return null;
        final String mk = rk + "\n" + copy;
        if (!missingOf.containsKey(mk)) {
            missingOf.put(mk, null);
            WzApp.pool.execute(() -> {
                java.util.List<String> m = null;
                try {
                    m = Transfer.missing(this, g.id, d);
                } catch (Exception e) {
                    WzApp.reportBug("received files check", e);
                }
                final java.util.List<String> got = m;
                WzApp.runOnMain(() -> {
                    missingOf.put(mk, got);
                    if (got != null && !got.isEmpty() && onPage(g)) renderIfIdle();
                });
            });
            return null;
        }
        java.util.List<String> m = missingOf.get(mk);
        if (m == null || m.isEmpty()) return null;
        Long at = wantedAt.get(rk);
        if (Api.account != null && (at == null || System.currentTimeMillis() - at > 10 * 60 * 1000L)) {
            wantedAt.put(rk, System.currentTimeMillis());
            final JSONArray lines = new JSONArray(m);
            WzApp.pool.execute(() -> {
                try {
                    Api.wantTransfer(g.id, d.optString("id"), lines, TransferSend.deviceName(this));
                } catch (Exception e) {
                    if (!(e instanceof java.io.IOException)) WzApp.reportBug("asking for game files", e);
                }
            });
        }
        return m;
    }

    private void receive(final Game g, final JSONObject offer, final boolean asZip) {
        final String rk = g.id + "/" + offer.optString("data");
        if (receiving.containsKey(rk)) return;
        final String from = offer.optString("device", Tr.t("your other device"));
        receiving.put(rk, Tr.f("Getting the files from {0}…", from));
        render();
        WzApp.pool.execute(() -> {
            String where = null, error = null;
            try {
                final long[] shown = {0};
                where = Transfer.receive(this, g.id, offer, asZip, (done, total) -> {
                    long now = System.currentTimeMillis();
                    if (now - shown[0] < 250 && done < total) return;
                    shown[0] = now;
                    final String line = Tr.f("Getting the files from {0}…", from)
                            + (total > 0 ? " " + Tr.f("{0}% of {1}", done * 100 / total, Util.mb(total)) : "");
                    WzApp.runOnMain(() -> {
                        receiving.put(rk, line);
                        if (onPage(g)) renderIfIdle();
                    });
                });
            } catch (Exception e) {
                error = e.getMessage();
                if (!(e instanceof java.io.IOException)) WzApp.reportBug("receiving game files", e);
            }
            final String w = where, err = error;
            WzApp.runOnMain(() -> {
                receiving.remove(rk);
                if (w != null) {
                    WzApp.app.prefs.edit().putString("received." + rk, w + "\n" + from)
                            .putString("receivedcopy." + rk, copyKey(g, offer.optString("data"))).apply();
                    missingOf.clear();
                    if (Api.account != null) WzApp.pool.execute(() -> {
                        try {
                            Api.unwantTransfer(g.id, offer.optString("data"));
                        } catch (Exception ignored) {
                            // it lapses by itself
                        }
                    });
                    toast(Tr.f("Received from {0}", from));
                } else {
                    toast(Tr.f("Could not get the files: {0}", err));
                }
                if (onPage(g)) render();
            });
        });
    }

    // ------------------------------------------------ game files to another device

    /** "<game>/<data id>" → what this phone offers now (static: outlives a recreated activity). */
    private static final Map<String, TransferSend> sending = new HashMap<>();
    /** "<game>/<data id>" → the line shown while a pick is being read and packed. */
    private static final Map<String, String> preparing = new HashMap<>();
    private static final int PICK_FILE = 41, PICK_FOLDER = 42;
    /** What the open picker is for: game id, data id. */
    private String[] picking;
    private long sendShownAt;

    /**
     * "Send to my other devices": the files this device already has (what an earlier transfer
     * saved, or the folder picked last time) go without a question; only when there are none
     * does the player choose — straight into the folder picker when the game wants a folder.
     */
    private void askWhatToSend(final Game g, final JSONObject d) {
        startSending(g, d, null, true);
    }

    /** A send waiting for the storage permission: game id, data id. */
    private String[] sendAfterGrant;
    private static final int READ_STORAGE = 43;

    /** Nothing known on this device: let Warpzone look by itself (once), else the player points at the files. */
    private void askWhereTheyAre(final Game g, final JSONObject d) {
        if (!TransferSend.canReadShared(this)) {
            new AlertDialog.Builder(this).setTitle(Tr.t("Find the game files?"))
                    .setMessage(Tr.f("Warpzone can look for {0} on this device by itself, now and for every game, if you allow it access to the files here (once). It only reads them to send them to your devices.",
                            (Game.text(d, "label").isEmpty() ? Tr.t("the game files") : Game.text(d, "label"))))
                    .setPositiveButton(Tr.t("Allow"), (x, y) -> askStorage(g, d))
                    .setNeutralButton(Tr.t("Choose them myself"), (x, y) -> askByPicker(g, d))
                    .setNegativeButton(Tr.t("Cancel"), null).show();
            return;
        }
        askByPicker(g, d);
    }

    private void askStorage(Game g, JSONObject d) {
        sendAfterGrant = new String[]{g.id, d.optString("id")};
        if (android.os.Build.VERSION.SDK_INT >= 30) {
            try {
                startActivity(new Intent(Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION, Uri.parse("package:" + getPackageName())));
            } catch (android.content.ActivityNotFoundException e) {
                try {
                    startActivity(new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION));
                } catch (android.content.ActivityNotFoundException e2) {
                    sendAfterGrant = null;
                    askByPicker(g, d);
                }
            }
        } else {
            requestPermissions(new String[]{android.Manifest.permission.READ_EXTERNAL_STORAGE}, READ_STORAGE);
        }
    }

    @Override
    public void onRequestPermissionsResult(int req, String[] perms, int[] res) {
        super.onRequestPermissionsResult(req, perms, res);
        if (req == READ_STORAGE) sendAfterStorage();
    }

    /** Back from the permission: send now, or let the player choose when it was not given. */
    private void sendAfterStorage() {
        String[] w = sendAfterGrant;
        sendAfterGrant = null;
        if (w == null) return;
        Game g = game(w[0]);
        JSONObject d = null;
        JSONArray all = g == null ? null : g.data();
        for (int i = 0; all != null && i < all.length(); i++) {
            JSONObject o = all.optJSONObject(i);
            if (o != null && w[1].equals(o.optString("id"))) d = o;
        }
        if (g == null || d == null || Api.account == null) return;
        if (TransferSend.canReadShared(this)) startSending(g, d, null, true);
        else askByPicker(g, d);
    }

    private void askByPicker(final Game g, final JSONObject d) {
        if (TransferSend.wantsFolder(d)) {
            toast(Tr.f("Choose the folder of {0}", (Game.text(d, "label").isEmpty() ? Tr.t("the game files") : Game.text(d, "label"))));
            pick(g, d, true);
            return;
        }
        new AlertDialog.Builder(this).setTitle(Tr.f("Send {0}", (Game.text(d, "label").isEmpty() ? Tr.t("the game files") : Game.text(d, "label"))))
                .setMessage(Tr.f("Choose the files on this device; your other devices with Warpzone (same network) can then get them. Pick what {0} wants on a computer: a single file, or the whole folder.", g.name))
                .setPositiveButton(Tr.t("A folder"), (x, y) -> pick(g, d, true))
                .setNeutralButton(Tr.t("A file"), (x, y) -> pick(g, d, false))
                .setNegativeButton(Tr.t("Cancel"), null).show();
    }

    private void pick(Game g, JSONObject d, boolean folder) {
        picking = new String[]{g.id, d.optString("id")};
        Intent i;
        if (folder) {
            i = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
            // Open where received files are (Download/Warpzone/<game>).
            try {
                i.putExtra(android.provider.DocumentsContract.EXTRA_INITIAL_URI, android.provider.DocumentsContract.buildDocumentUri(
                        "com.android.externalstorage.documents", "primary:" + Transfer.shownDir(g.id)));
            } catch (Exception ignored) {
            }
            i.addFlags(Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION);
        } else {
            i = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            i.addCategory(Intent.CATEGORY_OPENABLE);
            i.setType("*/*");
        }
        i.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        try {
            startActivityForResult(i, folder ? PICK_FOLDER : PICK_FILE);
        } catch (android.content.ActivityNotFoundException e) {
            toast(Tr.t("This device has no file picker"));
        }
    }

    @Override
    protected void onActivityResult(int req, int res, Intent data) {
        super.onActivityResult(req, res, data);
        if (req != PICK_FILE && req != PICK_FOLDER) return;
        final String[] what = picking;
        picking = null;
        if (res != RESULT_OK || data == null || data.getData() == null || what == null) return;
        final Game g = game(what[0]);
        if (g == null) return;
        JSONObject d = null;
        JSONArray all = g.data();
        for (int i = 0; i < all.length(); i++) {
            JSONObject o = all.optJSONObject(i);
            if (o != null && what[1].equals(o.optString("id"))) d = o;
        }
        if (d != null) startSending(g, d, data.getData(), req == PICK_FOLDER);
    }

    /** Whether the game page of {@code g} is shown (a reload of the list makes new Game objects). */
    private boolean onPage(Game g) {
        return page != null && g != null && page.id.equals(g.id);
    }

    private void startSending(final Game g, final JSONObject d, final Uri uri, final boolean folder) {
        final String rk = g.id + "/" + d.optString("id");
        if (preparing.containsKey(rk)) return;
        TransferSend old = sending.remove(rk);
        if (old != null) old.stop();
        preparing.put(rk, uri == null ? Tr.t("Looking for the files…") : Tr.t("Reading the files…"));
        render();
        final String label = Game.text(d, "label");
        new Thread(() -> {
            TransferSend.Prepared p = null;
            String err = null;
            TransferSend ts = null;
            try {
                final long[] shown = {0};
                TransferSend.Progress pr = (line, done, total) -> {
                    long now = System.currentTimeMillis();
                    if (now - shown[0] < 500) return;
                    shown[0] = now;
                    final String l = line + " " + (total > 0 ? Tr.f("{0}% of {1}", done * 100 / total, Util.mb(total)) : Util.mb(done));
                    WzApp.runOnMain(() -> {
                        preparing.put(rk, l);
                        if (onPage(g)) renderIfIdle();
                    });
                };
                if (uri == null) {
                    String kept = WzApp.app.prefs.getString("sendfrom." + rk, null);
                    p = TransferSend.prepareKnown(this, g.id, g.name, d, kept == null ? null : Uri.parse(kept), pr);
                    if (p == null) {
                        if (kept != null) WzApp.app.prefs.edit().remove("sendfrom." + rk).apply();
                        WzApp.runOnMain(() -> {
                            preparing.remove(rk);
                            keepAwake();
                            if (onPage(g)) render();
                            askWhereTheyAre(g, d);
                        });
                        return;
                    }
                } else {
                    p = folder ? TransferSend.prepareFolder(this, uri, d, pr) : TransferSend.prepareFile(this, uri, pr);
                    if (folder) {
                        // Next time this folder is sent without asking.
                        try {
                            getContentResolver().takePersistableUriPermission(uri, Intent.FLAG_GRANT_READ_URI_PERMISSION);
                            WzApp.app.prefs.edit().putString("sendfrom." + rk, uri.toString()).apply();
                        } catch (SecurityException ignored) {
                        }
                    }
                }
                ts = new TransferSend(this, g.id, d.optString("id"), label, p, () -> WzApp.runOnMain(this::sendChanged));
            } catch (Exception e) {
                if (p != null) p.discard();
                err = e.getMessage() != null ? e.getMessage() : e.toString();
                if (!(e instanceof java.io.IOException) && !(e instanceof SecurityException)) WzApp.reportBug("sending game files", e);
            }
            final TransferSend t = ts;
            final String er = err;
            WzApp.runOnMain(() -> {
                preparing.remove(rk);
                if (t != null) sending.put(rk, t);
                else toast(Tr.f("Could not offer the files: {0}", er));
                keepAwake();
                if (onPage(g)) render();
            });
        }, "wz-transfer-prepare").start();
    }

    private void stopSending(String rk) {
        TransferSend t = sending.remove(rk);
        if (t != null) t.stop();
        keepAwake();
        render();
    }

    /** A sender's status moved: drop finished ones, show it (at most once a second while it streams). */
    private void sendChanged() {
        boolean gone = false;
        for (java.util.Iterator<TransferSend> it = sending.values().iterator(); it.hasNext(); ) {
            if (it.next().stopped) {
                it.remove();
                gone = true;
            }
        }
        if (gone) keepAwake();
        boolean streaming = false;
        for (TransferSend t : sending.values()) if (t.active.get() > 0) streaming = true;
        long now = System.currentTimeMillis();
        // Progress at most once a second; a start, an end or an error always.
        if (page != null && (gone || !streaming || now - sendShownAt > 1000)) {
            sendShownAt = now;
            renderIfIdle();
        }
    }

    /** The screen stays on while this phone offers files: a sleeping phone drops off the network. */
    private void keepAwake() {
        if (sending.isEmpty() && preparing.isEmpty()) getWindow().clearFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        else getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
    }

    private void sendCard(LinearLayout c, final Game g, JSONObject d, final String rk) {
        String prep = preparing.get(rk);
        TransferSend t = sending.get(rk);
        if (prep != null) {
            Ui.add(c, Ui.text(prep, 14, Ui.ACCENT2), Ui.fill(), 0, 8);
        } else if (t != null && !t.stopped) {
            long size = t.file.size;
            String state = t.active.get() > 0
                    ? Tr.t("Sending to your other device…") + (size > 0 ? " " + Tr.f("{0}% of {1}", t.current * 100 / size, Util.mb(size)) : "")
                    : t.done.get() > 0 ? Tr.n(t.done.get(), "Sent to one device. Still offering.", "Sent to {0} devices. Still offering.")
                    : t.file.from != null
                    ? Tr.f("Offering {0} ({1}) from {2} to your other devices: open this game in Warpzone there and choose “Get from {3}”. Keep Warpzone open here, on the same network.",
                            t.file.name, Util.mb(size), t.file.from, TransferSend.deviceName(this))
                    : Tr.f("Offering {0} ({1}) to your other devices: open this game in Warpzone there and choose “Get from {2}”. Keep Warpzone open here, on the same network.",
                            t.file.name, Util.mb(size), TransferSend.deviceName(this));
            Ui.add(c, Ui.text(state, 13, Ui.OK), Ui.fill(), 0, 8);
            if (t.error != null) Ui.add(c, Ui.text(Tr.f("Renewing the offer failed: {0}", t.error), 13, Ui.WARN), Ui.fill(), 0, 4);
            Ui.add(c, Ui.button(Tr.t("Stop sending"), false, v -> stopSending(rk)), Ui.wrap(), 0, 8);
        } else if (Api.account != null) {
            Ui.add(c, Ui.button(Tr.t("Send to my other devices"), false, v -> askWhatToSend(g, d)), Ui.wrap(), 0, 8);
        }
    }

    private void gamePage(LinearLayout body, final Game g) {
        loadChangelog(g);
        loadOffers(g);
        TextView back = Ui.button("‹  " + Tr.t("Library"), false, v -> onBackPressed());
        Ui.add(body, back, Ui.wrap(), 0, 14);

        LinearLayout head = Ui.row();
        head.setGravity(Gravity.TOP);
        TileView t = new TileView(this, g);
        t.setClickable(false);
        t.setFocusable(false);
        tiles.put(g.id, t);
        head.addView(t, new LinearLayout.LayoutParams(Ui.dp(wide() ? 170 : 116), ViewGroup.LayoutParams.WRAP_CONTENT));
        LinearLayout info = Ui.column();
        info.setPadding(Ui.dp(16), 0, 0, 0);
        TextView name = Ui.text(g.name, 24, Color.WHITE);
        name.setTypeface(Typeface.create("sans-serif-black", Typeface.NORMAL));
        info.addView(name, Ui.fill());
        if (!g.tagline().isEmpty()) Ui.add(info, Ui.text(g.tagline(), 15, Ui.MUTED), Ui.fill(), 0, 8);
        LinearLayout chips = Ui.row();
        for (String tag : g.tags()) Ui.add(chips, Ui.chip(tag, tag.equals(Tr.t("online")) || tag.equals(Tr.t("ranked")) ? Ui.OK : Ui.WARN), Ui.wrap(), 6, 0);
        HorizontalScrollView hs = new HorizontalScrollView(this);
        hs.setHorizontalScrollBarEnabled(false);
        // Only the chips' row: nothing for the D-pad to stop on.
        hs.setFocusable(false);
        hs.setDescendantFocusability(ViewGroup.FOCUS_BLOCK_DESCENDANTS);
        hs.addView(chips);
        Ui.add(info, hs, Ui.fill(), 0, 8);
        String counts = (g.localPlayers() > 1 ? Tr.n(g.localPlayers(), "{0} player on one device", "{0} players on one device") : "")
                + (g.onlinePlayers() > 0 ? (g.localPlayers() > 1 ? " · " : "") + Tr.f("up to {0} online", g.onlinePlayers()) : "");
        if (!counts.isEmpty()) Ui.add(info, Ui.text(counts, 13, Ui.TEXT), Ui.fill(), 0, 6);
        String have = g.installedVersion(), latest = g.latestVersion();
        String ver = have != null ? Tr.f("Installed {0}", have) + (g.updateAvailable() ? " · " + Tr.f("{0} available", latest) : "")
                : latest != null ? Tr.f("Version {0}", latest) + (g.asset() != null ? " · " + Util.mb(g.asset().optLong("size")) : "")
                        : Tr.t("No release yet");
        info.addView(Ui.text(ver, 13, g.updateAvailable() ? Ui.WARN : Ui.DIM), Ui.fill());
        // The game's earlier app (`launch.android_earlier`) keeps its own saves: shown, never removed.
        final String earlier = g.earlierInstalled();
        if (earlier != null) {
            LinearLayout er = Ui.row();
            er.addView(Ui.text(Tr.t("An older app of this game is still on this device, with its own data."), 13, Ui.DIM), Ui.weight(1));
            Ui.add(er, Ui.button(Tr.t("Show it"), false, v -> {
                try {
                    startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:" + earlier)));
                } catch (Exception e) {
                    toast(earlier);
                }
            }), Ui.wrap(), 8, 0);
            Ui.add(info, er, Ui.fill(), 0, 6);
        }
        head.addView(info, Ui.weight(1));
        Ui.add(body, head, Ui.fill(), 0, 16);

        LinearLayout actions = Ui.row();
        boolean inst = g.installed() != null;
        if (g.busy == null) {
            if (inst && g.updateAvailable()) {
                Ui.add(actions, Ui.button(Tr.f("Update to {0}", latest), true, v -> install(g)), Ui.weight(1), 10, 0);
                Ui.add(actions, Ui.button(Tr.t("Play"), false, v -> startDefault(g)), Ui.weight(1), g.canHost() ? 10 : 0, 0);
            } else if (inst && warpByDefault() && warps(g)) {
                Ui.add(actions, Ui.button("⚡ Warp", true, v -> play(g, WARP)), Ui.weight(1), 10, 0);
            } else if (inst) {
                Ui.add(actions, Ui.button(Tr.t("Play"), true, v -> play(g, null)), Ui.weight(1), g.canHost() ? 10 : 0, 0);
            } else {
                TextView b = Ui.button(g.asset() != null ? Tr.t("Install") : Tr.t("No Android build yet"), true, v -> install(g));
                Ui.enable(b, g.asset() != null);
                Ui.add(actions, b, Ui.weight(1), 0, 0);
            }
            // Warp: straight into the game with the players and settings of last time.
            // Starting in warp mode by default: the other way is with the menus.
            if (warps(g) && warpByDefault())
                Ui.add(actions, Ui.button(Tr.t("Start with menus"), false, v -> play(g, null)), Ui.weight(1), g.canHost() ? 10 : 0, 0);
            else if (warps(g))
                Ui.add(actions, Ui.button("⚡ Warp", false, v -> play(g, WARP)), Ui.weight(1), g.canHost() ? 10 : 0, 0);
            // Vanilla: the original's look, no warp, no Warpzone integration (2026-11-19).
            if (inst && !g.updateAvailable() && hasVanilla(g))
                Ui.add(actions, Ui.button(Tr.t("Vanilla"), false, v -> play(g, VANILLA)), Ui.weight(1), g.canHost() ? 10 : 0, 0);
            if (inst && g.canHost())
                Ui.add(actions, Ui.button(Tr.t("Host online"), false, v -> play(g, g.args("host", null))), Ui.weight(1), 0, 0);
            // The first D-pad press lands on the main action (Install / Play / Warp).
            if (actions.getChildCount() > 0) actions.getChildAt(0).setFocusedByDefault(true);
            // On a wide tablet the buttons keep a hand's width, not the whole screen.
            int wdp = getResources().getConfiguration().screenWidthDp;
            // On a wide tablet the buttons sit in the header, under the title (the space beside the
            // cover is otherwise empty); on a phone they span the page under it.
            if (wdp > 1000) {
                LinearLayout.LayoutParams alp = new LinearLayout.LayoutParams(Ui.dp(560), ViewGroup.LayoutParams.WRAP_CONTENT);
                alp.topMargin = Ui.dp(12);
                info.addView(actions, alp);
            } else body.addView(actions, Ui.fill());
        } else {
            // Updating: the installed version still starts at once (2026-11-29); an
            // automatic update installs only once the launcher is in front again.
            if (inst) {
                TextView now = Ui.button(Tr.t("Play now"), true, v -> startDefault(g));
                now.setFocusedByDefault(true);
                Ui.add(body, now, Ui.wrap(), 0, 10);
            }
            pageBusy = Ui.text(g.busy, 14, Ui.ACCENT2);
            // A confirm dialog left without an answer comes back with a tap.
            pageBusy.setOnClickListener(v -> Installer.reconfirm(this, g.id));
            body.addView(pageBusy, Ui.fill());
            pageBar = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
            pageBar.setMax(100);
            pageBar.setIndeterminate(g.progress < 0);
            if (g.progress >= 0) pageBar.setProgress(g.progress);
            pageBar.setProgressTintList(android.content.res.ColorStateList.valueOf(Ui.ACCENT));
            body.addView(pageBar, Ui.fill());
        }
        if (inst) {
            TextView un = Ui.text(Tr.t("Uninstall"), 13, Ui.DIM);
            un.setPadding(0, Ui.dp(10), 0, 0);
            un.setOnClickListener(v -> {
                try {
                    startActivity(new Intent(Intent.ACTION_DELETE, Uri.parse("package:" + g.pkg)));
                } catch (Exception e) {
                    toast(e.getMessage());
                }
            });
            body.addView(un, Ui.wrap());
        }

        // A wide tablet: rooms and game files on the left, about, features and news on the right.
        final boolean split = getResources().getConfiguration().screenWidthDp >= 1100;
        final LinearLayout colL, colR;
        if (split) {
            LinearLayout cols = Ui.row();
            cols.setGravity(Gravity.TOP);
            colL = Ui.column();
            colR = Ui.column();
            Ui.add(cols, colL, Ui.weight(1), 28, 0);
            cols.addView(colR, Ui.weight(1));
            body.addView(cols, Ui.fill());
        } else {
            colL = body;
            colR = body;
        }

        // Open rooms of this game.
        JSONArray rs = rooms.get(g.id);
        if (g.onlinePlayers() > 0) {
            colL.addView(Ui.section(Tr.t("Open rooms")), Ui.fill());
            if (rs == null || rs.length() == 0) {
                colL.addView(Ui.text(g.canHost() ? (g.installed() != null ? Tr.t("No public rooms right now. Host one with “Host online” above, or join a private game with its code on the Rooms tab.")
                        : Tr.t("No public rooms right now. Install the game to host one, or join a private game with its code on the Rooms tab."))
                        : Tr.t("No public rooms right now."), 14, Ui.MUTED), Ui.fill());
            } else {
                for (int i = 0; i < rs.length(); i++) roomCard(colL, g, rs.optJSONObject(i), false);
            }
        }

        // The player's own game files.
        JSONArray data = g.data();
        for (int i = 0; i < data.length(); i++) {
            JSONObject d = data.optJSONObject(i);
            if (d == null) continue;
            if (i == 0) colL.addView(Ui.section(Tr.t("Your game files")), Ui.fill());
            LinearLayout c = Ui.card();
            c.addView(Ui.text(Game.text(d, "label"), 16, Ui.TEXT), Ui.fill());
            String about = Game.text(d, "description");
            if (!about.isEmpty()) Ui.add(c, Ui.text(about, 13, Ui.MUTED), Ui.fill(), 0, 8);
            Ui.add(c, Ui.text(Tr.t("On Android the game itself asks for them on its first start."), 13, Ui.DIM), Ui.fill(), 0, 8);
            final String rk = g.id + "/" + d.optString("id");
            final boolean asZip = d.optBoolean("android_zip", false);
            String saved = WzApp.app.prefs.getString("received." + rk, null);
            String busy = receiving.get(rk);
            if (busy != null) {
                Ui.add(c, Ui.text(busy, 14, Ui.ACCENT2), Ui.fill(), 0, 8);
            } else if (saved != null) {
                String[] p = saved.split("\n", 2);
                String from = p.length > 1 ? p[1] : Tr.t("your other device");
                java.util.List<String> stale = staleFiles(g, d, rk);
                if (stale != null) {
                    StringBuilder names = new StringBuilder();
                    for (String l : stale) names.append(names.length() > 0 ? ", " : "").append(l.substring(l.lastIndexOf('/') + 1));
                    Ui.add(c, Ui.text(Tr.f("This version of {0} also needs {1}, which was not sent then. Warpzone on your computer sends the files again by itself while it runs (same network); they are fetched here as soon as they are offered.",
                            g.name, names.toString()), 13, Ui.WARN), Ui.fill(), 0, 8);
                    JSONArray os = offers.get(g.id);
                    for (int k = 0; os != null && k < os.length(); k++) {
                        JSONObject o = os.optJSONObject(k);
                        if (o != null && d.optString("id").equals(o.optString("data")) && autoFetched.add(o.optString("id"))) {
                            final JSONObject take = o;
                            WzApp.main.post(() -> receive(g, take, asZip));
                            break;
                        }
                    }
                }
                Ui.add(c, Ui.text(asZip && p[0].endsWith(".zip")
                        ? Tr.f("Received from {0}: in {1}. Tap it in the Files app and open it with {2}.", from, p[0], g.name)
                        : Tr.f("Received from {0}: in {1}. When {2} asks for its files, choose them there.", from, p[0], g.name), 13, Ui.OK), Ui.fill(), 0, 8);
            }
            JSONArray os = offers.get(g.id);
            boolean offered = false;
            for (int k = 0; busy == null && os != null && k < os.length(); k++) {
                final JSONObject o = os.optJSONObject(k);
                if (o == null || !d.optString("id").equals(o.optString("data"))) continue;
                offered = true;
                Ui.add(c, Ui.button(Tr.f("Get from {0} ({1})", o.optString("device", Tr.t("your other device")), Util.mb(o.optLong("size"))),
                        true, v -> receive(g, o, asZip)), Ui.fill(), 0, 8);
            }
            if (!offered && busy == null && saved == null && Api.account != null && !sending.containsKey(rk))
                Ui.add(c, Ui.text(Tr.t("Have them on a computer? Open this game in Warpzone there and choose “Send to my other devices”; they then show up here (same network)."), 13, Ui.DIM), Ui.fill(), 0, 8);
            if (busy == null) sendCard(c, g, d, rk);
            JSONArray buy = d.optJSONArray("buy");
            LinearLayout links = Ui.row();
            for (int k = 0; buy != null && k < buy.length(); k++) {
                final JSONObject l = buy.optJSONObject(k);
                if (l == null) continue;
                Ui.add(links, Ui.button(l.optString("label"), false, v -> open(l.optString("url"))), Ui.wrap(), 8, 0);
            }
            if (links.getChildCount() > 0) {
                HorizontalScrollView s = new HorizontalScrollView(this);
                s.setHorizontalScrollBarEnabled(false);
                s.addView(links);
                c.addView(s, Ui.fill());
            }
            Ui.add(colL, c, Ui.fill(), 0, 10);
        }

        String desc = g.localText("description");
        if (!desc.isEmpty()) {
            colR.addView(Ui.section(Tr.t("About")), Ui.fill());
            Ui.add(colR, Ui.text(desc, 15, 0xffc8c8dc), Ui.fill(), 0, 8);
        }
        String req = g.localText("requires");
        if (!req.isEmpty()) Ui.add(colR, Ui.text(Tr.f("Needs: {0}", req), 13, Ui.MUTED), Ui.fill(), 0, 8);
        featureList(split ? colL : colR, g, split);
        final String home = g.text("homepage");
        if (!home.isEmpty()) Ui.add(colR, Ui.button(Tr.t("Homepage"), false, v -> open(home)), Ui.wrap(), 0, 8);

        JSONArray log = changelogs.get(g.id);
        if (log != null && log.length() > 0) {
            colR.addView(Ui.section(Tr.t("What's new")), Ui.fill());
            for (int i = 0; i < Math.min(5, log.length()); i++) {
                JSONObject e = log.optJSONObject(i);
                if (e == null) continue;
                LinearLayout c = Ui.card();
                LinearLayout top = Ui.row();
                String title = e.optString("name");
                if (title.isEmpty()) title = e.optString("version");
                top.addView(Ui.text(title, 15, Ui.TEXT), Ui.weight(1));
                top.addView(Ui.text(Util.dateTime(e.optString("published")), 12, Ui.DIM), Ui.wrap());
                c.addView(top, Ui.fill());
                CharSequence notes = Util.rich(Game.text(e, "notes"));
                if (notes.length() > 900) notes = new android.text.SpannableStringBuilder(notes.subSequence(0, 900)).append("…");
                if (notes.length() > 0) {
                    TextView n = Ui.text("", 13, Ui.MUTED);
                    n.setText(notes);
                    n.setPadding(0, Ui.dp(6), 0, 0);
                    c.addView(n, Ui.fill());
                }
                Ui.add(colR, c, Ui.fill(), 0, 10);
            }
        }
    }

    /** What the game offers of the Warpzone baseline (only with `[features]`). */
    private void featureList(LinearLayout body, Game g, boolean narrow) {
        if (g.d.optJSONObject("features") == null) return;
        body.addView(Ui.section(Tr.t("Warpzone features")), Ui.fill());
        // What the colours mean, as on the desktop.
        LinearLayout key = Ui.row();
        String[] keys = {"● " + Tr.t("yes"), "● " + Tr.t("partly"), "● " + Tr.t("no"), "● " + Tr.t("does not apply")};
        int[] kc = {Ui.OK, Ui.WARN, Features.MISSING, Ui.DIM};
        for (int i = 0; i < keys.length; i++) Ui.add(key, Ui.text(keys[i], 13, kc[i]), Ui.wrap(), 16, 0);
        Ui.add(body, key, Ui.fill(), 0, 8);
        List<Features.Line> lines = Features.checklist(g.d, true);
        // What the game states, in two columns on a wide screen; what it does not say, in one line.
        List<String[]> stated = new ArrayList<>();
        List<String> unstated = new ArrayList<>();
        for (String[] b : Features.BASELINE) {
            boolean has = false;
            for (Features.Line x : lines) if (x.key.equals(b[0])) has = true;
            if (has) stated.add(b);
            else unstated.add(Tr.t(b[1]));
        }
        int cols = !narrow && getResources().getConfiguration().screenWidthDp >= 900 ? 2 : 1;
        int per = (stated.size() + cols - 1) / cols;
        LinearLayout grid = Ui.row();
        grid.setGravity(Gravity.TOP);
        for (int c = 0; c < cols; c++) {
            LinearLayout col = Ui.column();
            for (int i = c * per; i < Math.min(stated.size(), (c + 1) * per); i++) featureRow(col, stated.get(i), lines);
            Ui.add(grid, col, Ui.weight(1), c < cols - 1 ? 24 : 0, 0);
        }
        body.addView(grid, Ui.fill());
        if (!unstated.isEmpty())
            Ui.add(body, Ui.text(Tr.f("Not stated by the game: {0}", TextUtils.join(", ", unstated)), 13, Ui.DIM), Ui.fill(), 0, 6);
    }

    private void featureRow(LinearLayout body, String[] b, List<Features.Line> lines) {
        Features.Line l = null;
        for (Features.Line x : lines) if (x.key.equals(b[0])) l = x;
        String st = l != null ? l.status : null;
        int col = Features.YES.equals(st) ? Ui.OK : Features.PARTIAL.equals(st) ? Ui.WARN : Features.NO.equals(st) ? Features.MISSING : Ui.DIM;
        String what = st == null ? Tr.t("not stated") : Features.NA.equals(st) ? Tr.t("does not apply") : Features.NO.equals(st) ? Tr.t("no")
                : !l.detail.isEmpty() ? l.detail : Features.YES.equals(st) ? Tr.t("yes") : Tr.t("partly");
        // A count below the baseline names the goal, so "up to 8" is not read as full marks.
        if (Features.PARTIAL.equals(st) && b[0].equals("local_players")) what += " · " + Tr.f("goal: {0}", 12);
        if (Features.PARTIAL.equals(st) && b[0].equals("online_players")) what += " · " + Tr.f("goal: {0}", 16);
        LinearLayout row = Ui.row();
        row.setGravity(Gravity.CENTER_VERTICAL);
        Ui.add(row, new Features.IconView(this, b[0], col, Ui.BG), Ui.wrap(), 10, 0);
        boolean bright = Features.YES.equals(st) || Features.PARTIAL.equals(st);
        Ui.add(row, Ui.text(Tr.t(b[1]), 14, bright ? Ui.TEXT : Ui.MUTED), Ui.wrap(), 8, 0);
        row.addView(Ui.text(what, 13, col), Ui.weight(1));
        Ui.add(body, row, Ui.fill(), 0, 6);
        if (l != null && l.reason != null) {
            TextView why = Ui.text(l.reason, 12, Ui.DIM);
            why.setPadding(Ui.dp(30), 0, 0, 0);
            Ui.add(body, why, Ui.fill(), 0, 6);
        }
    }

    private void roomCard(LinearLayout body, final Game g, final JSONObject r, boolean withGame) {
        if (r == null) return;
        LinearLayout c = Ui.card();
        LinearLayout top = Ui.row();
        LinearLayout left = Ui.column();
        TextView name = Ui.text(r.optString("name"), 16, Color.WHITE);
        name.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        left.addView(name, Ui.fill());
        List<String> bits = new ArrayList<>(), tags = new ArrayList<>();
        if (withGame) bits.add(g.name);
        bits.add(Tr.n(r.optInt("max_players"), "{1} / {0} player", "{1} / {0} players", r.optInt("players")));
        if (r.optBoolean("ranked")) tags.add(Tr.t("ranked"));
        JSONObject aud = r.optJSONObject("audience");
        if (aud != null) {
            JSONArray langs = aud.optJSONArray("languages");
            List<String> ls = new ArrayList<>();
            for (int i = 0; langs != null && i < langs.length(); i++) ls.add(langs.optString(i).toUpperCase());
            if (!ls.isEmpty()) tags.add(TextUtils.join(" ", ls));
            String skill = aud.optString("skill", "any");
            // Only what sets a room apart: mixed skill and casual are the default.
            if (skill.equals("beginners")) tags.add(Tr.t("beginners welcome"));
            else if (skill.equals("experienced")) tags.add(Tr.t("experienced"));
            else if (!skill.equals("any") && !skill.equals("mixed")) tags.add(skill);
            String style = aud.optString("style", "any");
            if (style.equals("serious")) tags.add(Tr.t("serious"));
            else if (style.equals("learning")) tags.add(Tr.t("learning"));
            else if (!style.equals("any") && !style.equals("casual")) tags.add(style);
        }
        String entry = r.optString("entry");
        if (entry.equals("code")) tags.add(Tr.t("code needed"));
        else if (entry.equals("approve")) tags.add(Tr.t("host lets you in"));
        left.addView(Ui.text(TextUtils.join(" · ", bits), 13, Ui.MUTED), Ui.fill());
        // The room's audience as chips, as on the desktop.
        if (!tags.isEmpty()) {
            LinearLayout chips = Ui.row();
            for (String tg : tags) Ui.add(chips, Ui.chip(tg, tg.equals(Tr.t("ranked")) ? Ui.OK : Ui.MUTED), Ui.wrap(), 6, 0);
            Ui.add(left, chips, Ui.wrap(), 0, 0);
            ((LinearLayout.LayoutParams) chips.getLayoutParams()).topMargin = Ui.dp(6);
        }
        // The fields the descriptor wants shown (rooms.display).
        JSONObject meta = r.optJSONObject("metadata");
        JSONObject rd = g.d.optJSONObject("rooms");
        JSONArray disp = rd != null ? rd.optJSONArray("display") : null;
        List<String> shownMeta = new ArrayList<>();
        for (int i = 0; meta != null && disp != null && i < disp.length(); i++) {
            JSONObject f = disp.optJSONObject(i);
            if (f == null) continue;
            String v = meta.optString(f.optString("key"), "");
            if (!v.isEmpty()) shownMeta.add(Game.text(f, "label") + ": " + v);
        }
        if (!shownMeta.isEmpty()) left.addView(Ui.text(TextUtils.join(" · ", shownMeta), 13, Ui.DIM), Ui.fill());
        top.addView(left, Ui.weight(1));
        boolean full = r.optInt("players") >= r.optInt("max_players") && r.optInt("max_players") > 0;
        boolean inst = g.installed() != null;
        TextView b = Ui.button(full ? Tr.t("Full") : inst ? Tr.t("Join") : Tr.t("Install to join"), inst && !full, v -> {
            if (g.installed() == null) {
                page = g;
                render();
            } else {
                joinRoom(g, r);
            }
        });
        Ui.enable(b, !full);
        top.addView(b, Ui.wrap());
        c.addView(top, Ui.fill());
        Ui.add(body, c, Ui.fill(), 0, 10);
    }

    private void roomsPage(LinearLayout body) {
        header(body, Tr.t("Open rooms"), true);
        LinearLayout c = Ui.card();
        c.addView(Ui.text(Tr.t("Join by code or invite link"), 14, Ui.MUTED), Ui.fill());
        LinearLayout r = Ui.row();
        r.setPadding(0, Ui.dp(8), 0, 0);
        final EditText code = Ui.field(Tr.t("Code, e.g. K7QM3X"), false);
        code.setText(codeInput);
        code.setImeOptions(EditorInfo.IME_ACTION_GO);
        code.setInputType(android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS
                | android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        final TextView[] joinBtn = new TextView[1];
        code.addTextChangedListener(new Watch(s -> {
            codeInput = s;
            // Nothing to join until a code is there.
            if (joinBtn[0] != null) Ui.enable(joinBtn[0], !s.trim().isEmpty());
        }));
        code.setOnEditorActionListener((v, id, e) -> {
            joinCode(code.getText().toString());
            return true;
        });
        Ui.add(r, code, Ui.weight(1), 10, 0);
        joinBtn[0] = Ui.button(Tr.t("Join"), true, v -> joinCode(code.getText().toString()));
        Ui.enable(joinBtn[0], !code.getText().toString().trim().isEmpty());
        r.addView(joinBtn[0], Ui.wrap());
        c.addView(r, Ui.fill());
        TextView pad = Ui.smallButton(Tr.t("Enter with controller buttons"), v -> PadCode.enter(this, PadCode.ROOM, k -> {
            codeInput = k;
            joinCode(k);
        }));
        LinearLayout.LayoutParams plp = Ui.wrap();
        plp.topMargin = Ui.dp(8);
        // Only with a gamepad: on touch alone the buttons mean nothing.
        if (padConnected()) c.addView(pad, plp);
        Ui.add(body, c, Ui.fill(), 0, 14);

        int n = 0;
        for (Game g : games) {
            JSONArray rs = rooms.get(g.id);
            for (int i = 0; rs != null && i < rs.length(); i++, n++) roomCard(body, g, rs.optJSONObject(i), true);
        }
        if (n == 0) {
            String msg = !online ? Tr.t("Offline: rooms show up once the server is reachable.")
                    : games.isEmpty() ? Tr.t("No game has an Android version yet.")
                            : Tr.t("No public rooms right now. Host one from a game's page, or join a private game with its code.");
            body.addView(Ui.text(msg, 15, Ui.MUTED), Ui.fill());
        }
    }

    /** Achievements, leaderboards and ladders (2026-11-24): see {@link Scores}. */
    private void scoresPage(LinearLayout body) {
        LinearLayout h = Ui.row();
        h.addView(Ui.heading(Tr.t("Scores")), Ui.weight(1));
        LinearLayout.LayoutParams lp = Ui.wrap();
        lp.bottomMargin = Ui.dp(6);
        h.addView(Ui.smallButton(Tr.t("Refresh"), v -> scores.reload()), lp);
        body.addView(h, Ui.fill());
        scores.render(body, catalog);
    }

    private void feedbackPage(LinearLayout body) {
        header(body, Tr.t("Feedback"), false);
        body.addView(Ui.text(Tr.t("Found a problem or have an idea? No account needed: it goes to the Warpzone server, which passes it on to the people who make the game (their AI tools may read it). Please leave out anything personal."), 14, Ui.MUTED), Ui.fill());

        body.addView(Ui.section(Tr.t("About")), Ui.fill());
        LinearLayout which = Ui.row();
        List<String[]> opts = new ArrayList<>();
        opts.add(new String[] {"warpzone", "Warpzone"});
        for (Game g : games) opts.add(new String[] {g.id, g.name});
        for (final String[] o : opts) {
            TextView b = Ui.button(o[1], o[0].equals(fbGame), v -> {
                fbGame = o[0];
                render();
            });
            Ui.add(which, b, Ui.wrap(), 8, 0);
        }
        HorizontalScrollView hs = new HorizontalScrollView(this);
        hs.setHorizontalScrollBarEnabled(false);
        hs.addView(which);
        body.addView(hs, Ui.fill());

        body.addView(Ui.section(Tr.t("What is it")), Ui.fill());
        LinearLayout kinds = Ui.row();
        Ui.add(kinds, Ui.button(Tr.t("Problem"), fbKind.equals("bug"), v -> {
            fbKind = "bug";
            render();
        }), Ui.weight(1), 8, 0);
        Ui.add(kinds, Ui.button(Tr.t("Idea"), fbKind.equals("idea"), v -> {
            fbKind = "idea";
            render();
        }), Ui.weight(1), 0, 0);
        Ui.add(body, kinds, Ui.fill(), 0, 14);

        final EditText title = Ui.field(fbKind.equals("bug") ? Tr.t("In one line: what went wrong?") : Tr.t("In one line: what would you like?"), false);
        title.setText(fbTitle);
        title.addTextChangedListener(new Watch(s -> fbTitle = s));
        Ui.add(body, title, Ui.fill(), 0, 10);
        final EditText detail = Ui.field(fbKind.equals("bug") ? Tr.t("What did you do, what happened, what did you expect? (optional)")
                : Tr.t("Anything else? (optional)"), true);
        detail.setText(fbDetail);
        detail.addTextChangedListener(new Watch(s -> fbDetail = s));
        Ui.add(body, detail, Ui.fill(), 0, 12);
        final TextView send = Ui.button(Tr.t("Send"), true, null);
        // Nothing to send until there is a line.
        Ui.enable(send, !fbTitle.trim().isEmpty() && !Tr.t("Sending…").equals(fbStatus));
        title.addTextChangedListener(new Watch(x -> Ui.enable(send, !x.trim().isEmpty())));
        send.setOnClickListener(v -> {
            final String t = fbTitle.trim();
            if (t.isEmpty()) {
                toast(Tr.t("Write one line first"));
                return;
            }
            Ui.enable(send, false);
            fbStatus = Tr.t("Sending…");
            render();
            final String game = fbGame, kind = fbKind, d = fbDetail.trim();
            WzApp.pool.execute(() -> {
                String res;
                try {
                    Api.feedback(game, kind, t, d);
                    res = Tr.t("Thank you — it was sent.");
                } catch (Exception e) {
                    res = Tr.f("Not sent: {0}", e.getMessage());
                }
                final String r = res;
                WzApp.runOnMain(() -> {
                    fbStatus = r;
                    if (r.equals(Tr.t("Thank you — it was sent."))) {
                        fbTitle = "";
                        fbDetail = "";
                    }
                    render();
                });
            });
        });
        Ui.add(body, send, Ui.wrap(), 0, 10);
        if (fbStatus != null) body.addView(Ui.text(fbStatus, 14, fbStatus.equals(Tr.t("Thank you — it was sent.")) ? Ui.OK : Ui.MUTED), Ui.fill());
    }

    private void settingsPage(LinearLayout body) {
        header(body, Tr.t("Settings"), false);

        playerSection(body);
        gameSettings(body);
        serverSection(body);
        betaSection(body);
        librarySettings(body);
    }

    /**
     * Settings → For all games (2026-11-16): volumes, vsync and language,
     * passed to every game start as `warpzone.settings` (CommonSettings).
     */
    private void gameSettings(LinearLayout body) {
        body.addView(Ui.section(Tr.t("For all games")), Ui.fill());
        body.addView(Ui.text(Tr.t("Every Warpzone game started from here starts with these (games built for it; a game may still offer its own)."),
                13, Ui.DIM), Ui.fill());
        String[][] vols = {{"master", Tr.t("Volume")}, {"music", Tr.t("Music")}, {"effects", Tr.t("Effects")}};
        for (String[] vk : vols) {
            final String which = vk[0];
            LinearLayout r = Ui.row();
            r.setGravity(Gravity.CENTER_VERTICAL);
            TextView name = Ui.text(vk[1], 14, Ui.TEXT);
            Ui.add(r, name, new LinearLayout.LayoutParams(Ui.dp(84), ViewGroup.LayoutParams.WRAP_CONTENT), 0, 0);
            final TextView pct = Ui.text("", 14, Ui.MUTED);
            SeekBar sb = new SeekBar(this);
            sb.setMax(100);
            sb.setKeyProgressIncrement(5);
            sb.setProgress(Math.round(CommonSettings.volume(which) * 100));
            pct.setText(sb.getProgress() + " %");
            sb.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener() {
                @Override public void onProgressChanged(SeekBar s, int p, boolean user) {
                    pct.setText(p + " %");
                    if (user) CommonSettings.setVolume(which, p / 100f);
                }
                @Override public void onStartTrackingTouch(SeekBar s) {}
                @Override public void onStopTrackingTouch(SeekBar s) {}
            });
            Ui.add(r, sb, Ui.weight(1), 8, 0);
            pct.setGravity(Gravity.END);
            r.addView(pct, new LinearLayout.LayoutParams(Ui.dp(56), ViewGroup.LayoutParams.WRAP_CONTENT));
            LinearLayout.LayoutParams lp = Ui.fill();
            lp.topMargin = Ui.dp(6);
            body.addView(r, lp);
        }
        Switch vs = new Switch(this);
        vs.setText(Tr.t("Vertical sync"));
        vs.setTextColor(Ui.TEXT);
        vs.setTextSize(14);
        vs.setChecked(CommonSettings.get().optBoolean("vsync", true));
        vs.setOnCheckedChangeListener((v, on) -> CommonSettings.put("vsync", on));
        LinearLayout.LayoutParams vlp = Ui.fill();
        vlp.topMargin = Ui.dp(8);
        body.addView(vs, vlp);
        String lang = CommonSettings.get().optString("language", "auto");
        // Warpzone's own language too (2026-12-06): render() follows it at once.
        TextView lb = Ui.smallButton(Tr.f("Language: {0}", CommonSettings.languageName(lang)), v -> {
            String[] names = new String[CommonSettings.LANGUAGES.length];
            for (int k = 0; k < names.length; k++) names[k] = CommonSettings.languageName(CommonSettings.LANGUAGES[k][0]);
            new AlertDialog.Builder(this).setTitle(Tr.t("Language of Warpzone and the games")).setItems(names, (d, w) -> {
                CommonSettings.put("language", CommonSettings.LANGUAGES[w][0]);
                render();
            }).show();
        });
        LinearLayout.LayoutParams llp = Ui.wrap();
        llp.topMargin = Ui.dp(8);
        body.addView(lb, llp);
    }

    /** The server address: behind a button unless it is not the default one. */
    private void serverSection(LinearLayout body) {
        if (!showServer && WzApp.server().equals(WzApp.DEFAULT_SERVER)) {
            body.addView(Ui.section(Tr.t("Server")), Ui.fill());
            TextView more = Ui.smallButton(Tr.t("Change the server address…"), v -> {
                showServer = true;
                render();
            });
            body.addView(more, Ui.wrap());
            return;
        }
        body.addView(Ui.section(Tr.t("Server")), Ui.fill());
        LinearLayout r = Ui.row();
        final EditText srv = Ui.field(WzApp.DEFAULT_SERVER, false);
        srv.setText(WzApp.server());
        srv.setInputType(android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_VARIATION_URI);
        Ui.add(r, srv, Ui.weight(1), 10, 0);
        r.addView(Ui.button(Tr.t("Save"), false, v -> {
            String s = srv.getText().toString().trim();
            if (s.isEmpty()) s = WzApp.DEFAULT_SERVER;
            if (!s.startsWith("https://") && !s.equals(WzApp.DEFAULT_SERVER)
                    && !s.matches("http://(10\\.0\\.2\\.2|127\\.0\\.0\\.1|localhost)(:\\d+)?/?")) {
                toast(Tr.t("The server address starts with https://"));
                return;
            }
            WzApp.playerPrefs().edit().putString("server", s).apply();
            Api.serverChanged();
            linkCode = null;
            login();
            games.clear();
            rooms.clear();
            changelogs.clear();
            loaded = false;
            loadGames();
            toast(Tr.t("Saved"));
            render();
        }), Ui.wrap());
        body.addView(r, Ui.fill());
    }

    /** The private beta (2026-12-21): the key that unlocks the games that are not public yet. */
    private void betaSection(LinearLayout body) {
        body.addView(Ui.section(Tr.t("Private beta")), Ui.fill());
        if (WzApp.betaKey() != null) {
            body.addView(Ui.text(Tr.t("The private beta is unlocked: every game is shown."), 13, Ui.MUTED), Ui.fill());
            body.addView(Ui.smallButton(Tr.t("Forget the beta key"), v -> {
                WzApp.setBetaKey(null);
                reloadAfterBeta();
                toast(Tr.t("The beta key is forgotten."));
            }), Ui.wrap());
            return;
        }
        body.addView(Ui.text(Tr.t("Some games are still in a private beta; the beta key unlocks them."), 13, Ui.MUTED), Ui.fill());
        LinearLayout r = Ui.row();
        final EditText key = Ui.field(Tr.t("Beta key"), false);
        key.setInputType(android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_VARIATION_PASSWORD);
        Ui.add(r, key, Ui.weight(1), 10, 0);
        r.addView(Ui.button(Tr.t("Unlock"), false, v -> {
            final String k = key.getText().toString().trim();
            if (k.isEmpty()) return;
            WzApp.setBetaKey(k);
            new Thread(() -> {
                boolean ok = false;
                try {
                    Object info = Api.get(Api.api("/info"));
                    ok = info instanceof org.json.JSONObject && ((org.json.JSONObject) info).optBoolean("beta", false);
                } catch (Exception ignored) {
                }
                final boolean accepted = ok;
                runOnUiThread(() -> {
                    if (accepted) {
                        reloadAfterBeta();
                        toast(Tr.t("Beta key accepted: the beta games are in the library."));
                    } else {
                        WzApp.setBetaKey(null);
                        toast(Tr.t("That beta key is not right."));
                    }
                    render();
                });
            }).start();
        }), Ui.wrap());
        body.addView(r, Ui.fill());
    }

    private void reloadAfterBeta() {
        games.clear();
        rooms.clear();
        changelogs.clear();
        loaded = false;
        loadGames();
        render();
    }

    private void librarySettings(LinearLayout body) {
        body.addView(Ui.section(Tr.t("Library")), Ui.fill());
        body.addView(Ui.text(Tr.t("Choosing a game:"), 14, Ui.MUTED), Ui.fill());
        LinearLayout ta = Ui.row();
        String cur = tileAction();
        String[][] choices = {{"details", Tr.t("Show details")}, {"play", Tr.t("Play")}, {"warp", "⚡ Warp"}};
        for (int k = 0; k < choices.length; k++) {
            final String key = choices[k][0];
            Ui.add(ta, Ui.button(choices[k][1], key.equals(cur), v -> {
                WzApp.playerPrefs().edit().putString("tile_action", key).apply();
                render();
            }), Ui.wrap(), k < choices.length - 1 ? 8 : 0, 0);
        }
        LinearLayout.LayoutParams tlp = Ui.fill();
        tlp.topMargin = Ui.dp(6);
        body.addView(ta, tlp);
        if (!cur.equals("details"))
            body.addView(Ui.text((cur.equals("play") ? Tr.t("Play starts with the menus, also in warp mode.") + " " : "")
                    + Tr.t("A long press on a tile (Y on a controller) opens the game's page. Games that are not installed open their page."), 13, Ui.DIM), Ui.fill());
        Switch wd = new Switch(this);
        wd.setText(Tr.t("Start games in warp mode (games that have it go straight into play; “Start with menus” on the game page and Play on a tile still open the menus)"));
        wd.setTextColor(Ui.TEXT);
        wd.setTextSize(14);
        wd.setChecked(warpByDefault());
        wd.setOnCheckedChangeListener((v, on) -> WzApp.playerPrefs().edit().putBoolean("warp_by_default", on).apply());
        LinearLayout.LayoutParams wlp = Ui.fill();
        wlp.topMargin = Ui.dp(8);
        body.addView(wd, wlp);
        Switch hm = new Switch(this);
        hm.setText(Tr.t("Show only the installed games (“Show all games” beside Refresh brings back the others)"));
        hm.setTextColor(Ui.TEXT);
        hm.setTextSize(14);
        hm.setChecked(hideMissing());
        hm.setOnCheckedChangeListener((v, on) -> WzApp.playerPrefs().edit().putBoolean("hide_missing", on).apply());
        LinearLayout.LayoutParams hlp = Ui.fill();
        hlp.topMargin = Ui.dp(8);
        body.addView(hm, hlp);

        body.addView(Ui.section(Tr.t("Updates")), Ui.fill());
        Switch au = new Switch(this);
        au.setText(Tr.t("Update games and Warpzone automatically (downloads by itself while Warpzone is open and installs when you are back in Warpzone; Android 12 and newer install updates without asking)"));
        au.setTextColor(Ui.TEXT);
        au.setTextSize(14);
        au.setChecked(autoUpdates());
        final Switch wo = new Switch(this);
        wo.setText(Tr.t("Only on Wi-Fi"));
        wo.setTextColor(Ui.TEXT);
        wo.setTextSize(14);
        wo.setChecked(autoUpdatesWifiOnly());
        wo.setEnabled(autoUpdates());
        au.setOnCheckedChangeListener((v, on) -> {
            WzApp.playerPrefs().edit().putBoolean("auto_update", on).apply();
            wo.setEnabled(on);
            if (on) autoUpdate();
        });
        wo.setOnCheckedChangeListener((v, on) -> {
            WzApp.playerPrefs().edit().putBoolean("auto_update_wifi", on).apply();
            if (!on) autoUpdate();
        });
        body.addView(au, Ui.fill());
        LinearLayout.LayoutParams wolp = Ui.fill();
        wolp.topMargin = Ui.dp(6);
        wolp.leftMargin = Ui.dp(24);
        body.addView(wo, wolp);

        body.addView(Ui.section(Tr.t("Installing games")), Ui.fill());
        boolean may = getPackageManager().canRequestPackageInstalls();
        // A state with a colour, not just a sentence: allowed (green) or still to allow (with the button).
        body.addView(Ui.text(may ? Tr.t("✓ Allowed: Warpzone may install the games it downloads. Android still asks you to confirm each one.")
                : Tr.t("Not allowed yet: Android asks once before Warpzone may install the games it downloads."), 14, may ? Ui.OK : Ui.WARN), Ui.fill());
        if (!may) {
            TextView b = Ui.button(Tr.t("Allow"), false, v -> startActivity(new Intent(
                    Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + getPackageName()))));
            LinearLayout.LayoutParams lp = Ui.wrap();
            lp.topMargin = Ui.dp(8);
            body.addView(b, lp);
        }

        body.addView(Ui.section(Tr.t("Problems")), Ui.fill());
        Switch sw = new Switch(this);
        sw.setText(Tr.t("Send crash reports of this app automatically (what crashed and where; nothing personal)"));
        sw.setTextColor(Ui.TEXT);
        sw.setTextSize(14);
        sw.setChecked(WzApp.reportCrashes());
        sw.setOnCheckedChangeListener((v, on) -> WzApp.playerPrefs().edit().putBoolean("report_crashes", on).apply());
        body.addView(sw, Ui.fill());

        body.addView(Ui.section("Warpzone"), Ui.fill());
        body.addView(Ui.text(Tr.f("Warpzone for Android {0}", WzApp.app.version), 15, Ui.TEXT), Ui.fill());
        LinearLayout b = Ui.row();
        b.setPadding(0, Ui.dp(8), 0, 0);
        Ui.add(b, Ui.button(Tr.t("Check for updates"), false, v -> checkLauncherUpdate(true)), Ui.wrap(), 8, 0);
        Ui.add(b, Ui.button(Tr.t("Website"), false, v -> open(WzApp.server())), Ui.wrap(), 8, 0);
        HorizontalScrollView hs = new HorizontalScrollView(this);
        hs.setHorizontalScrollBarEnabled(false);
        hs.addView(b);
        body.addView(hs, Ui.fill());
        body.addView(Ui.button(Tr.t("Source code and licences"), false, v -> open("https://github.com/warpzone-gg/warpzone")),
                withTop(Ui.wrap(), 8));
        TextView about = Ui.text(Tr.t("Open source (MIT). Tile art from SteamGridDB, by its community."), 13, Ui.DIM);
        about.setPadding(0, Ui.dp(12), 0, 0);
        body.addView(about, Ui.fill());
    }

    /**
     * The player: this device's name (rename, link code), or choosing one, or
     * linking to another device's player; and the other players kept on this
     * device to switch between.
     */
    private void playerSection(LinearLayout body) {
        body.addView(Ui.section(Tr.t("Player")), Ui.fill());
        body.addView(Ui.text(Tr.t("No password and no e-mail: this device's key is your login. Games started from here play as this player. A link code makes another device play as the same player."), 14, Ui.MUTED), Ui.fill());
        JSONObject acc = Api.account;
        if (!Api.loggedIn) {
            // Without a login the player is still the one the last login left
            // (2026-12-11): say so, and the other players can be switched to.
            String name = Identity.currentName();
            if (name != null) body.addView(Ui.text(Tr.f("Playing as {0}", name), 16, Ui.TEXT), withTop(Ui.fill(), 8));
            body.addView(Ui.text(online ? Tr.t("Connecting…") : Tr.t("Cannot reach the server."), 15, name != null ? Ui.MUTED : Ui.TEXT), withTop(Ui.fill(), 8));
            otherPlayers(body, false);
            return;
        }
        if (acc != null) {
            body.addView(Ui.text(Tr.f("Playing as {0}", acc.optString("username")), 16, Ui.TEXT), withTop(Ui.fill(), 8));

            LinearLayout n = Ui.row();
            final EditText name = Ui.field(Tr.t("new name"), false);
            name.setText(renameInput);
            name.addTextChangedListener(new Watch(t -> renameInput = t));
            Ui.add(n, name, Ui.weight(1), 10, 0);
            TextView rn = Ui.button(Tr.t("Rename"), false, v -> rename(renameInput));
            Ui.enable(rn, accountBusy == null);
            n.addView(rn, Ui.wrap());
            body.addView(n, withTop(Ui.fill(), 8));
            body.addView(Ui.text(Tr.t("Ratings, friends and saved data stay with the player; every linked device gets the new name."),
                    13, Ui.MUTED), withTop(Ui.fill(), 4));

            LinearLayout r = Ui.row();
            TextView b = Ui.button(Tr.t("Get a link code"), false, v -> getLinkCode());
            Ui.enable(b, accountBusy == null);
            Ui.add(r, b, Ui.wrap(), 12, 0);
            if (linkCode != null) {
                TextView c = Ui.text(linkCode, 20, Ui.ACCENT);
                c.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
                c.setTextIsSelectable(true);
                r.addView(c, Ui.wrap());
            }
            body.addView(r, withTop(Ui.fill(), 12));
            View padCode = linkCode != null ? PadCode.show(this, linkCode) : null;
            if (padCode != null) body.addView(padCode, withTop(Ui.fill(), 8));
            if (linkCode != null) {
                body.addView(Ui.text(Tr.t("Valid 10 minutes. Enter it on the other device: Settings, “Link this device” — as letters or, with a controller, as the buttons above."), 13, Ui.MUTED),
                        withTop(Ui.fill(), 4));
            }
            LinearLayout u = Ui.row();
            TextView unlink = Ui.button(Tr.t("Unlink this device…"), false, v -> askUnlink(acc.optString("username")));
            Ui.enable(unlink, accountBusy == null);
            Ui.add(u, unlink, Ui.wrap(), 12, 0);
            TextView del = Ui.button(Tr.t("Delete player…"), false, v -> askDelete(acc.optString("username")));
            del.setTextColor(Features.MISSING);
            Ui.enable(del, accountBusy == null);
            u.addView(del, Ui.wrap());
            body.addView(u, withTop(Ui.fill(), 16));
            body.addView(Ui.text(Tr.f("Unlink: this device stops playing as {0}; the player stays on its other devices. Delete: the player, its ratings and scores are gone on every device.",
                    acc.optString("username")),
                    13, Ui.MUTED), withTop(Ui.fill(), 4));
            otherPlayers(body, true);
            return;
        }
        LinearLayout r = Ui.row();
        final EditText name = Ui.field(Tr.t("player name (3–16 letters, digits, _ -)"), false);
        name.setText(nameInput);
        Ui.add(r, name, Ui.weight(1), 10, 0);
        final TextView choose = Ui.button(accountBusy != null ? accountBusy : Tr.t("Choose"), true, v -> account(false, nameInput));
        // Lit only for a name the server takes (3–16 letters, digits, _ and -).
        final String valid = "[A-Za-z0-9_-]{3,16}";
        Ui.enable(choose, accountBusy == null && nameInput.trim().matches(valid));
        name.addTextChangedListener(new Watch(t -> {
            nameInput = t;
            Ui.enable(choose, accountBusy == null && t.trim().matches(valid));
        }));
        r.addView(choose, Ui.wrap());
        body.addView(r, withTop(Ui.fill(), 8));
        body.addView(Ui.text(Tr.t("Or play as the player of another device: get a link code there (Settings on Android, Players on a computer) and enter it here."),
                14, Ui.MUTED), withTop(Ui.fill(), 10));
        LinearLayout l = Ui.row();
        final EditText code = Ui.field(Tr.t("link code"), false);
        code.setText(linkInput);
        code.setInputType(android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS);
        final TextView[] linkBtn = new TextView[1];
        code.addTextChangedListener(new Watch(t -> {
            linkInput = t;
            if (linkBtn[0] != null) Ui.enable(linkBtn[0], accountBusy == null && !t.trim().isEmpty());
        }));
        Ui.add(l, code, Ui.weight(1), 10, 0);
        TextView link = Ui.button(Tr.t("Link this device"), false, v -> account(true, linkInput));
        linkBtn[0] = link;
        Ui.enable(link, accountBusy == null && !linkInput.trim().isEmpty());
        l.addView(link, Ui.wrap());
        body.addView(l, withTop(Ui.fill(), 6));
        TextView padLink = Ui.smallButton(Tr.t("Enter with controller buttons"), v -> PadCode.enter(this, PadCode.LINK, k -> {
            linkInput = k;
            account(true, k);
        }));
        Ui.enable(padLink, accountBusy == null);
        LinearLayout.LayoutParams plp = Ui.wrap();
        plp.topMargin = Ui.dp(8);
        if (padConnected()) body.addView(padLink, plp);
        otherPlayers(body, false);
    }

    /** The other players kept on this device, to switch to; and a new one. */
    private void otherPlayers(LinearLayout body, boolean named) {
        java.util.List<String[]> others = Identity.shelved();
        if (others.isEmpty() && !named) return;
        body.addView(Ui.text(others.isEmpty() ? Tr.t("Another player on this device") : Tr.t("Other players on this device"), 15, Ui.TEXT),
                withTop(Ui.fill(), 16));
        for (final String[] p : others) {
            LinearLayout row = Ui.row();
            row.addView(Ui.text(p[1], 15, Ui.TEXT), Ui.weight(1));
            TextView sw = Ui.button(Tr.t("Switch"), false, v -> switchPlayer(p[0]));
            Ui.enable(sw, accountBusy == null);
            Ui.add(row, sw, Ui.wrap(), 8, 0);
            TextView rm = Ui.button(Tr.t("Remove…"), false, v -> askForget(p[0], p[1]));
            Ui.enable(rm, accountBusy == null);
            row.addView(rm, Ui.wrap());
            body.addView(row, withTop(Ui.fill(), 6));
        }
        if (named) {
            TextView add = Ui.button(accountBusy != null && accountBusy.equals(Tr.t("Switching…")) ? accountBusy : Tr.t("New player or link code"),
                    false, v -> switchPlayer(null));
            Ui.enable(add, accountBusy == null);
            body.addView(add, withTop(Ui.wrap(), 8));
            body.addView(Ui.text(Tr.t("Start a new player, or play as another device's player with its link code. This player stays here and can be switched back to."), 13, Ui.MUTED), withTop(Ui.fill(), 4));
        }
    }

    private static LinearLayout.LayoutParams withTop(LinearLayout.LayoutParams lp, int dp) {
        lp.topMargin = Ui.dp(dp);
        return lp;
    }

    /** TextWatcher that only wants the new text. */
    private static final class Watch implements android.text.TextWatcher {
        interface On {
            void text(String s);
        }

        private final On on;

        Watch(On on) {
            this.on = on;
        }

        @Override
        public void beforeTextChanged(CharSequence s, int a, int b, int c) {
        }

        @Override
        public void onTextChanged(CharSequence s, int a, int b, int c) {
        }

        @Override
        public void afterTextChanged(android.text.Editable s) {
            on.text(s.toString());
        }
    }
}
