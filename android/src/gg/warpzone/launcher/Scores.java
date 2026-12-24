package gg.warpzone.launcher;

import android.view.View;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;

/**
 * The Scores tab (2026-11-24, the request: "bitte auch Achievements und
 * Leaderboards und Ladders anzeigen"): the player's achievements, the
 * leaderboards and the ladder standings of every game in the catalog — also
 * those without an Android build, since they are the same player's on every
 * device. Read from the server (docs/api.md) when shown; nothing is kept.
 */
final class Scores {
    /** Re-render the page once something arrived. */
    interface Host {
        void changed();
    }

    static final String ACHIEVEMENTS = "achievements", BOARDS = "boards", LADDERS = "ladders";

    private final Host host;
    String view = ACHIEVEMENTS;
    /** The game open in the achievement list, the chosen game, board, key of a family, queue and season. */
    private String openGame, game, board, key, queue, season;
    /** Answers by path: a JSONObject, or a String with what went wrong. */
    private final Map<String, Object> cache = new HashMap<>();
    private final Set<String> loading = new HashSet<>();

    Scores(Host host) {
        this.host = host;
    }

    /** Refresh: everything again from the server. */
    void reload() {
        cache.clear();
        host.changed();
    }

    /** The answer for `path`, or null while it loads (it starts loading then). */
    private Object fetch(final String path) {
        if (cache.containsKey(path)) return cache.get(path);
        if (loading.add(path)) {
            WzApp.pool.execute(() -> {
                Object r;
                try {
                    r = Api.getAsPlayer(path);
                } catch (Api.HttpError e) {
                    r = e.status == 404 ? Tr.k("Nothing here yet.") : e.getMessage();
                } catch (java.io.IOException e) {
                    r = Tr.k("Offline: this shows up once the server is reachable.");
                } catch (Exception e) {
                    WzApp.reportBug("scores " + path.replaceAll("/accounts/[^/]+", "/accounts/…"), e);
                    r = e.toString();
                }
                final Object res = r;
                WzApp.runOnMain(() -> {
                    loading.remove(path);
                    cache.put(path, res);
                    host.changed();
                });
            });
        }
        return null;
    }

    void render(LinearLayout body, List<JSONObject> catalog) {
        LinearLayout pick = Ui.row();
        for (String[] v : new String[][] {{ACHIEVEMENTS, Tr.t("Achievements")}, {BOARDS, Tr.t("Leaderboards")}, {LADDERS, Tr.t("Ladders")}}) {
            Ui.add(pick, Ui.button(v[1], v[0].equals(view), x -> {
                view = v[0];
                host.changed();
            }), Ui.wrap(), 8, 0);
        }
        body.addView(scroller(pick), Ui.fill());
        body.addView(Ui.gap(6));
        if (view.equals(BOARDS)) boards(body, with(catalog, "leaderboards"));
        else if (view.equals(LADDERS)) ladders(body, with(catalog, "ladder"));
        else achievements(body, with(catalog, "achievements"));
    }

    // ------------------------------------------------------------ achievements

    private void achievements(LinearLayout body, List<JSONObject> games) {
        JSONObject acc = Api.account;
        if (acc == null) {
            note(body, Tr.t("Choose a player name in Settings: achievements belong to a player."));
            return;
        }
        if (games.isEmpty()) {
            note(body, Tr.t("No game has achievements yet."));
            return;
        }
        String user = acc.optString("username");
        Object r = fetch("/accounts/" + Api.q(user) + "/achievements");
        if (!(r instanceof JSONObject)) {
            note(body, r == null ? Tr.t("Loading…") : Tr.t(r.toString()));
            return;
        }
        // game → id → unlocked (unix seconds)
        Map<String, Map<String, Long>> got = new HashMap<>();
        JSONArray list = ((JSONObject) r).optJSONArray("achievements");
        for (int i = 0; list != null && i < list.length(); i++) {
            JSONObject e = list.optJSONObject(i);
            if (e == null) continue;
            Map<String, Long> m = got.get(e.optString("game"));
            if (m == null) got.put(e.optString("game"), m = new HashMap<>());
            m.put(e.optString("id"), e.optLong("unlocked"));
        }
        // The games with something unlocked first, the most recent first.
        List<JSONObject> order = new ArrayList<>(games);
        order.sort((a, b) -> Long.compare(latest(got.get(b.optString("id"))), latest(got.get(a.optString("id")))));
        int total = 0, points = 0;
        for (Map<String, Long> m : got.values()) total += m.size();
        for (JSONObject g : games) points += points(g, got.get(g.optString("id")));
        body.addView(Ui.text(user + ": " + Tr.f("{0} unlocked, {1} points", total, points), 15, Ui.MUTED), Ui.fill());
        body.addView(Ui.gap(8));
        for (final JSONObject g : order) {
            final String id = g.optString("id");
            JSONArray all = g.optJSONArray("achievements");
            Map<String, Long> mine = got.get(id);
            int n = 0, pts = 0, max = 0;
            for (int i = 0; i < all.length(); i++) {
                JSONObject a = all.optJSONObject(i);
                if (a == null) continue;
                max += a.optInt("points");
                if (mine != null && mine.containsKey(a.optString("id"))) {
                    n++;
                    pts += a.optInt("points");
                }
            }
            LinearLayout c = Ui.card();
            boolean open = id.equals(openGame);
            LinearLayout top = Ui.row();
            top.addView(Ui.text(g.optString("name", id), 16, Ui.TEXT), Ui.weight(1));
            top.addView(Ui.text(n + " / " + all.length() + (max > 0 ? " · " + Tr.f("{0} / {1} points", pts, max) : ""), 13, n > 0 ? Ui.OK : Ui.MUTED), Ui.wrap());
            c.addView(top, Ui.fill());
            if (open) {
                for (int i = 0; i < all.length(); i++) {
                    JSONObject a = all.optJSONObject(i);
                    if (a != null) c.addView(achievement(a, mine != null ? mine.get(a.optString("id")) : null), Ui.fill());
                }
            }
            c.setBackground(Ui.pressable(Ui.round(Ui.PANEL, 12, Ui.LINE), 12));
            c.setClickable(true);
            c.setFocusable(true);
            c.setOnClickListener(v -> {
                openGame = id.equals(openGame) ? null : id;
                host.changed();
            });
            Ui.add(body, c, Ui.fill(), 0, 10);
        }
    }

    private View achievement(JSONObject a, Long unlocked) {
        boolean hidden = a.optBoolean("hidden", false) && unlocked == null;
        LinearLayout r = Ui.row();
        r.setPadding(0, Ui.dp(10), 0, 0);
        TextView mark = Ui.text(unlocked != null ? "✓" : "🔒", 16, unlocked != null ? Ui.OK : Ui.DIM);
        mark.setMinWidth(Ui.dp(28));
        r.addView(mark, Ui.wrap());
        LinearLayout t = Ui.column();
        t.addView(Ui.text(hidden ? Tr.t("Hidden achievement") : local(a.opt("name"), a.optString("id")), 15, unlocked != null ? Ui.TEXT : Ui.MUTED), Ui.fill());
        String d = hidden ? Tr.t("Earn it to see what it is.") : local(a.opt("description"), "");
        if (!d.isEmpty()) t.addView(Ui.text(d, 13, Ui.MUTED), Ui.fill());
        if (unlocked != null) t.addView(Ui.text(Tr.f("Unlocked {0}", Util.date(unlocked)), 12, Ui.DIM), Ui.fill());
        r.addView(t, Ui.weight(1));
        if (a.optInt("points") > 0) r.addView(Ui.text(a.optInt("points") + "", 13, Ui.MUTED), Ui.wrap());
        return r;
    }

    private static long latest(Map<String, Long> m) {
        long t = 0;
        if (m != null) for (long v : m.values()) t = Math.max(t, v);
        return t;
    }

    private static int points(JSONObject g, Map<String, Long> mine) {
        if (mine == null) return 0;
        int p = 0;
        JSONArray all = g.optJSONArray("achievements");
        for (int i = 0; all != null && i < all.length(); i++) {
            JSONObject a = all.optJSONObject(i);
            if (a != null && mine.containsKey(a.optString("id"))) p += a.optInt("points");
        }
        return p;
    }

    /** A descriptor text: a plain string, or one per language (the launcher's language, else English). */
    static String local(Object v, String fallback) {
        if (v instanceof String) return (String) v;
        if (!(v instanceof JSONObject)) return fallback;
        JSONObject m = (JSONObject) v;
        // The launcher's language, then the one asked for when we have no catalog of it (zh-Hant), then English.
        String s = m.optString(Tr.language(), "");
        String asked = Tr.normalise(CommonSettings.get().optString("language", "auto"));
        if (s.isEmpty() && asked != null) s = m.optString(asked, "");
        if (s.isEmpty()) s = m.optString("en", "");
        return s.isEmpty() ? fallback : s;
    }

    // ------------------------------------------------------------ leaderboards

    private void boards(LinearLayout body, List<JSONObject> games) {
        if (games.isEmpty()) {
            note(body, Tr.t("No game has leaderboards yet."));
            return;
        }
        JSONObject g = choose(body, games, game, id -> {
            game = id;
            board = key = null;
        });
        game = g.optString("id");
        JSONArray bs = g.optJSONArray("leaderboards");
        List<String[]> opts = new ArrayList<>();
        for (int i = 0; i < bs.length(); i++) {
            JSONObject b = bs.optJSONObject(i);
            if (b != null) opts.add(new String[] {b.optString("id"), Game.text(b, "title").isEmpty() ? b.optString("id") : Game.text(b, "title")});
        }
        if (opts.isEmpty()) return;
        board = chips(body, opts, board, id -> {
            board = id;
            key = null;
        });
        JSONObject b = null;
        for (int i = 0; i < bs.length(); i++) {
            JSONObject x = bs.optJSONObject(i);
            if (x != null && board.equals(x.optString("id"))) b = x;
        }
        String kind = b.optString("kind", "score");
        String path = "/games/" + Api.q(game) + "/boards/";
        if (b.optBoolean("per_key", false)) {
            // A family: one board per level or track; the most played first.
            Object k = fetch(path + Api.q(board) + "/keys?limit=100");
            if (!(k instanceof JSONObject)) {
                note(body, k == null ? Tr.t("Loading…") : Tr.t(k.toString()));
                return;
            }
            JSONArray keys = ((JSONObject) k).optJSONArray("keys");
            List<String[]> ko = new ArrayList<>();
            for (int i = 0; keys != null && i < keys.length(); i++) {
                JSONObject e = keys.optJSONObject(i);
                ko.add(new String[] {e.optString("key"), e.optString("key") + " · " + e.optInt("players")});
            }
            if (ko.isEmpty()) {
                note(body, Tr.t("No scores yet."));
                return;
            }
            key = chips(body, ko, key, id -> key = id);
            path += Api.q(board + "." + key);
        } else {
            path += Api.q(board);
        }
        Object r = fetch(path + "?season=all");
        if (!(r instanceof JSONObject)) {
            note(body, r == null ? Tr.t("Loading…") : Tr.t(r.toString()));
            return;
        }
        JSONObject res = (JSONObject) r;
        JSONArray es = res.optJSONArray("entries");
        LinearLayout c = Ui.card();
        c.addView(Ui.text("time".equals(kind) ? Tr.t("Fastest, all time") : "score".equals(kind) ? Tr.t("Highest, all time") : Tr.t("Fewest, all time"), 13, Ui.MUTED), Ui.fill());
        if (es == null || es.length() == 0) c.addView(Ui.text(Tr.t("No scores yet."), 15, Ui.MUTED), Ui.fill());
        String me = Api.account != null ? Api.account.optString("username") : "";
        for (int i = 0; es != null && i < es.length(); i++) {
            JSONObject e = es.optJSONObject(i);
            c.addView(line(e.optInt("rank", i + 1) + "", e.optString("username"), value(kind, e.optLong("value")), "", e.optString("username").equals(me)), Ui.fill());
        }
        JSONObject mine = res.optJSONObject("me");
        if (mine != null && mine.optInt("rank") > (es == null ? 0 : es.length())) {
            c.addView(Ui.gap(6));
            c.addView(line(mine.optInt("rank") + "", mine.optString("username"), value(kind, mine.optLong("value")), "", true), Ui.fill());
        }
        Ui.add(body, c, Ui.fill(), 0, 10);
    }

    /** A board's value: milliseconds as a time, else the number. */
    static String value(String kind, long v) {
        if (!"time".equals(kind)) return String.format(Locale.ROOT, "%,d", v);
        long m = v / 60000, s = v / 1000 % 60, ms = v % 1000;
        return m > 0 ? String.format(Locale.ROOT, "%d:%02d.%03d", m, s, ms) : String.format(Locale.ROOT, "%d.%03d s", s, ms);
    }

    // ------------------------------------------------------------ ladders

    private void ladders(LinearLayout body, List<JSONObject> games) {
        if (games.isEmpty()) {
            note(body, Tr.t("No game has a ranked ladder yet."));
            return;
        }
        JSONObject g = choose(body, games, game, id -> {
            game = id;
            queue = season = null;
        });
        if (!g.optString("id").equals(game)) queue = season = null;
        game = g.optString("id");
        JSONArray qs = g.optJSONArray("ladder");
        List<String[]> opts = new ArrayList<>();
        for (int i = 0; i < qs.length(); i++) {
            JSONObject q = qs.optJSONObject(i);
            if (q != null) opts.add(new String[] {q.optString("id"), Game.text(q, "title").isEmpty() ? q.optString("id") : Game.text(q, "title")});
        }
        if (opts.isEmpty()) return;
        queue = chips(body, opts, queue, id -> {
            queue = id;
            season = null;
        });
        String path = "/games/" + Api.q(game) + "/ladder/" + Api.q(queue) + (season != null ? "?season=" + Api.q(season) : "");
        Object r = fetch(path);
        if (!(r instanceof JSONObject)) {
            note(body, r == null ? Tr.t("Loading…") : Tr.t(r.toString()));
            return;
        }
        JSONObject res = (JSONObject) r;
        JSONArray seasons = res.optJSONArray("seasons");
        String current = res.optString("current_season");
        if (seasons != null && seasons.length() > 1) {
            List<String[]> so = new ArrayList<>();
            for (int i = 0; i < seasons.length(); i++) {
                String s = seasons.optString(i);
                so.add(new String[] {s, s.equals(current) ? Tr.f("{0} (now)", s) : s});
            }
            chips(body, so, season != null ? season : current, id -> season = id.equals(current) ? null : id);
        }
        JSONArray st = res.optJSONArray("standings");
        LinearLayout c = Ui.card();
        c.addView(line("#", Tr.t("Player"), Tr.t("Rating"), Tr.t("Games · wins"), false), Ui.fill());
        String me = Api.account != null ? Api.account.optString("username") : "";
        for (int i = 0; st != null && i < st.length(); i++) {
            JSONObject s = st.optJSONObject(i);
            c.addView(line(s.optInt("rank", i + 1) + "", s.optString("username"), Math.round(s.optDouble("rating")) + "",
                    s.optInt("games") + " · " + s.optInt("wins"), s.optString("username").equals(me)), Ui.fill());
        }
        if (st == null || st.length() == 0) c.addView(Ui.text(Tr.t("Nobody is ranked this season yet."), 15, Ui.MUTED), Ui.fill());
        int placing = res.optInt("placing");
        if (placing > 0) c.addView(Ui.text(Tr.n(placing, "{0} player is still playing their placement matches.", "{0} players are still playing their placement matches."), 13, Ui.MUTED), Ui.fill());
        Ui.add(body, c, Ui.fill(), 0, 10);
        body.addView(Ui.text(Tr.t("Find a match from the game itself: ranked matches are made by the game."), 13, Ui.DIM), Ui.fill());
    }

    // ------------------------------------------------------------ parts

    interface Pick {
        void picked(String id);
    }

    /** The games in `catalog` that have a non-empty array `field`, by name. */
    private static List<JSONObject> with(List<JSONObject> catalog, String field) {
        List<JSONObject> out = new ArrayList<>();
        for (JSONObject d : catalog) {
            JSONArray a = d.optJSONArray(field);
            if (a != null && a.length() > 0 && !d.optBoolean("hidden", false)) out.add(d);
        }
        out.sort((a, b) -> a.optString("name", a.optString("id")).compareToIgnoreCase(b.optString("name", b.optString("id"))));
        return out;
    }

    /** A row of game buttons; the chosen one (the first when none is) comes back. */
    private JSONObject choose(LinearLayout body, List<JSONObject> games, String chosen, Pick p) {
        List<String[]> opts = new ArrayList<>();
        JSONObject sel = games.get(0);
        for (JSONObject g : games) {
            opts.add(new String[] {g.optString("id"), g.optString("name", g.optString("id"))});
            if (g.optString("id").equals(chosen)) sel = g;
        }
        chips(body, opts, sel.optString("id"), p);
        return sel;
    }

    /** A scrolling row of buttons, one per `{id, label}`; returns the chosen id (the first when `chosen` is not there). */
    private String chips(LinearLayout body, List<String[]> opts, String chosen, Pick p) {
        String sel = opts.get(0)[0];
        for (String[] o : opts) if (o[0].equals(chosen)) sel = o[0];
        LinearLayout row = Ui.row();
        for (final String[] o : opts) {
            TextView b = Ui.smallButton(o[1], v -> {
                p.picked(o[0]);
                host.changed();
            });
            if (o[0].equals(sel)) {
                b.setBackground(Ui.pressable(Ui.round(Ui.ACCENT, 8, 0), 8));
                b.setTextColor(0xffffffff);
            }
            Ui.add(row, b, Ui.wrap(), 8, 0);
        }
        body.addView(scroller(row), Ui.fill());
        body.addView(Ui.gap(8));
        return sel;
    }

    private static HorizontalScrollView scroller(View row) {
        HorizontalScrollView hs = new HorizontalScrollView(Ui.ctx);
        hs.setHorizontalScrollBarEnabled(false);
        hs.addView(row);
        return hs;
    }

    private static LinearLayout line(String rank, String name, String value, String extra, boolean me) {
        LinearLayout r = Ui.row();
        r.setPadding(0, Ui.dp(5), 0, Ui.dp(5));
        int col = me ? Ui.ACCENT2 : Ui.TEXT;
        TextView k = Ui.text(rank, 14, Ui.MUTED);
        k.setMinWidth(Ui.dp(40));
        r.addView(k, Ui.wrap());
        r.addView(Ui.text(name, 15, col), Ui.weight(1));
        if (!extra.isEmpty()) {
            TextView x = Ui.text(extra, 13, Ui.MUTED);
            x.setPadding(Ui.dp(8), 0, Ui.dp(12), 0);
            r.addView(x, Ui.wrap());
        }
        r.addView(Ui.text(value, 15, col), Ui.wrap());
        return r;
    }

    private static void note(LinearLayout body, String s) {
        body.addView(Ui.text(s, 15, Ui.MUTED), Ui.fill());
    }
}
