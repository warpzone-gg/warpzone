package gg.warpzone.launcher;

import android.content.Context;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Path;
import android.graphics.RectF;
import android.view.View;

import org.json.JSONArray;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.List;

/**
 * The Warpzone baseline (docs/warpzone-game.md) as a descriptor's
 * `[features]` states it: the same verdicts as the desktop launcher and the
 * website (warpzone_protocol::features — keep them in step), and the same
 * icons (crates/launcher/src/features.rs), drawn on the canvas. Missing key =
 * unknown (no icon), "n/a" = does not apply (no icon), false = unsupported
 * (an icon on the tile).
 */
final class Features {
    private Features() {
    }

    /** Key, short name (translated where shown), one sentence — in the checklist's order. */
    static final String[][] BASELINE = {
            {"singleplayer", Tr.k("Single player"), "Play alone, unless the game is made for co-op only."},
            {"bots", Tr.k("Bots"), "Computer players wherever the game has opponents or teammates."},
            {"local_players", Tr.k("Players on one screen"), "At least twelve controllers on one machine."},
            {"local_modes", Tr.k("Couch modes"), "Single-player games played together: one shared screen, split screen, or side by side."},
            {"online_players", Tr.k("Online players"), "At least sixteen players online, mixed with local players."},
            {"online_native", Tr.k("Original online play"), "Plays with the original game's own online play."},
            {"online_direct", Tr.k("Direct play"), "Plays over the local network or a typed address, without any service."},
            {"archon", Tr.k("Archon mode"), "Several players control the same faction or character."},
            {"view_toggle", Tr.k("View toggle"), "One button switches between everyone's views and only your own."},
            {"resilient", Tr.k("Drop-in, drop-out"), "A dropped player pauses the game; anyone can take over a seat, hand it to a bot or join a running game."},
            {"ladder", Tr.k("Ranked ladder"), "Ranked matchmaking and seasons through Warpzone."},
            {"leaderboards", Tr.k("Leaderboards"), "Scores and times compared through Warpzone."},
            {"input", Tr.k("Every input"), "Keyboard and mouse, controller, and touch on Android — each polished."},
            {"glyphs", Tr.k("Controller glyphs"), "Proper Xbox-style button glyphs whenever a controller is used."},
            {"accounts_per_seat", Tr.k("An account per player"), "Every controller picks its own Warpzone account, with its own settings."},
            {"sync", Tr.k("Cloud sync"), "Settings, progress and savegames follow the player's account to every device."},
            {"offline", Tr.k("Works offline"), "Everything works without a connection and syncs later."},
            {"coop_campaign", Tr.k("Co-op campaign"), "The campaign played together, locally and online."},
            {"bot_training", Tr.k("Bot training"), "Headless self-play trains bots of many strengths, measured by a rating."},
            {"mods", Tr.k("Mods"), "Mods from the Warpzone mod archive, without touching the game's code."},
            {"warp", Tr.k("Warp mode"), "One button drops everyone straight into the game, and the warp menu switches games."},
            {"common_settings", Tr.k("Shared settings"), "Display mode, resolution and volume set once in the launcher for every game."},
            {"platforms_equal", Tr.k("Equal on all platforms"), "Linux, Windows and macOS (plus Android and handhelds where it makes sense), none second-class."},
    };

    static final String YES = "yes", PARTIAL = "partial", NO = "no", NA = "n/a";

    /** One verdict: `status` is YES, PARTIAL, NO or NA; `detail` says the value in words. */
    static final class Line {
        final String key, label, about, status, detail, reason;

        Line(String[] b, String status, String detail, String reason) {
            key = b[0];
            label = b[1];
            about = b[2];
            this.status = status;
            this.detail = detail;
            this.reason = reason;
        }
    }

    private static List<String> items(Object v) {
        List<String> out = new ArrayList<>();
        if (v instanceof JSONArray) {
            JSONArray a = (JSONArray) v;
            for (int i = 0; i < a.length(); i++) out.add(a.optString(i));
        }
        return out;
    }

    /** A descriptor's word ("keyboard", "split") in the launcher's language; one we do not know stays as it is. */
    private static String word(String w) {
        switch (w) {
            case "keyboard": return Tr.t("keyboard");
            case "mouse": return Tr.t("mouse");
            case "controller": return Tr.t("controller");
            case "touch": return Tr.t("touch");
            case "settings": return Tr.t("settings");
            case "progress": return Tr.t("progress");
            case "saves": return Tr.t("saves");
            case "shared": return Tr.t("shared");
            case "split": return Tr.t("split");
            case "side-by-side": return Tr.t("side-by-side");
            default: return w;
        }
    }

    private static String join(List<String> l) {
        StringBuilder b = new StringBuilder();
        for (String s : l) b.append(b.length() > 0 ? ", " : "").append(word(s));
        return b.toString();
    }

    /** The verdict on `key`, or null when the descriptor does not say (or says something unreadable). */
    private static String[] verdict(JSONObject f, String key, boolean android) {
        if (!f.has(key)) return null;
        Object v = f.opt(key);
        if (NA.equals(v)) return new String[] {NA, ""};
        switch (key) {
            case "local_players":
            case "online_players": {
                if (!(v instanceof Number)) return null;
                int n = ((Number) v).intValue(), base = key.equals("local_players") ? 12 : 16;
                if (n <= 1) return new String[] {NO, ""};
                return new String[] {n >= base ? YES : PARTIAL, Tr.f("up to {0}", n)};
            }
            case "local_modes":
            case "sync": {
                if (!(v instanceof JSONArray) && !Boolean.FALSE.equals(v)) return null;
                String[] all = key.equals("sync") ? new String[] {"settings", "progress", "saves"} : new String[] {"shared", "split", "side-by-side"};
                List<String> l = items(v);
                int have = 0;
                for (String a : all) if (l.contains(a)) have++;
                return new String[] {have == 0 ? NO : have == all.length ? YES : PARTIAL, join(l)};
            }
            case "input": {
                if (!(v instanceof JSONArray) && !Boolean.FALSE.equals(v)) return null;
                List<String> l = items(v);
                String s = !l.contains("controller") || !l.contains("keyboard") ? NO : android && !l.contains("touch") ? PARTIAL : YES;
                return new String[] {s, join(l)};
            }
            case "coop_campaign":
                if (Boolean.FALSE.equals(v)) return new String[] {NO, ""};
                if ("stock".equals(v)) return new String[] {PARTIAL, Tr.t("stock campaign")};
                if ("enhanced".equals(v)) return new String[] {YES, Tr.t("adapted for several factions")};
                return null;
            default:
                if (Boolean.TRUE.equals(v)) return new String[] {YES, ""};
                if (Boolean.FALSE.equals(v)) return new String[] {NO, ""};
                return null;
        }
    }

    /** Every stated feature of a descriptor (empty without `[features]`), in checklist order. */
    static List<Line> checklist(JSONObject d, boolean android) {
        List<Line> out = new ArrayList<>();
        JSONObject f = d.optJSONObject("features");
        if (f == null) return out;
        JSONObject why = f.optJSONObject("unsupported_reason");
        for (String[] b : BASELINE) {
            String[] v = verdict(f, b[0], android);
            if (v != null) out.add(new Line(b, v[0], v[1], why != null && why.has(b[0]) ? why.optString(b[0]) : null));
        }
        return out;
    }

    /** The features marked unsupported: one icon each on the tile. */
    static List<String> unsupported(JSONObject d) {
        List<String> out = new ArrayList<>();
        for (Line l : checklist(d, true)) if (NO.equals(l.status)) out.add(l.key);
        return out;
    }

    static boolean supports(JSONObject d, String key) {
        for (Line l : checklist(d, true)) if (l.key.equals(key)) return YES.equals(l.status);
        return false;
    }

    /** Badge colours: the icon, the chip it sits on, the chip's edge. */
    static final int MISSING = 0xfff47870, CHIP = 0xff161018, EDGE = 0xff844044;

    /** An unsupported-feature badge: the icon in red on a dark chip (opaque throughout). */
    static void badge(Canvas c, Paint p, RectF r, String key) {
        float s = r.width(), rad = s * 0.26f;
        p.setStyle(Paint.Style.FILL);
        p.setColor(CHIP);
        c.drawRoundRect(r, rad, rad, p);
        p.setStyle(Paint.Style.STROKE);
        p.setStrokeWidth(Math.max(1, s / 18f));
        p.setColor(EDGE);
        RectF in = new RectF(r);
        in.inset(p.getStrokeWidth() / 2, p.getStrokeWidth() / 2);
        c.drawRoundRect(in, rad, rad, p);
        p.setStyle(Paint.Style.FILL);
        icon(c, p, key, r.centerX(), r.centerY(), s * 0.8f, MISSING, CHIP);
    }

    /**
     * Draw the icon of feature `key` centred on (cx, cy), `size` pixels wide,
     * in `col`; `hole` is the colour of the cut-outs (what the icon sits on).
     * Drawn on an 18-unit grid like the desktop launcher's.
     */
    static void icon(Canvas c, Paint p, String key, float cx, float cy, float size, int col, int hole) {
        Icon i = new Icon(c, p, cx, cy, size / 18f, col, hole);
        switch (key) {
            case "singleplayer":
                i.dot(0, -3.6f, 3.2f);
                i.rect(-5.8f, 1.2f, 5.8f, 7.2f, 5, 1, col);
                break;
            case "bots":
                i.line(0, -7.6f, 0, -4.5f, 1.4f, col);
                i.dot(0, -7.6f, 1.5f);
                i.fill(-6, -5, 6, 5.6f, 2.5f);
                i.fill(-7.8f, -1.6f, -5, 2.2f, 1);
                i.fill(5, -1.6f, 7.8f, 2.2f, 1);
                i.pin(-2.6f, -0.8f, 1.6f);
                i.pin(2.6f, -0.8f, 1.6f);
                i.cut(-2.6f, 2.3f, 2.6f, 3.4f, 0);
                break;
            case "local_players":
                i.fill(-7.5f, -4.5f, 7.5f, 3.5f, 4);
                i.dot(-5, 2.5f, 3.2f);
                i.dot(5, 2.5f, 3.2f);
                i.cut(-6, -1.2f, -2, 0.2f, 0);
                i.cut(-4.7f, -2.5f, -3.3f, 1.5f, 0);
                i.pin(3.3f, -1.6f, 1);
                i.pin(5.2f, 0.3f, 1);
                break;
            case "local_modes":
                i.frame(-7.6f, -6, 7.6f, 6, 1.5f, 1.5f);
                i.fill(-0.7f, -6, 0.7f, 6, 0);
                i.dot(-3.8f, -1.2f, 1.7f);
                i.fill(-5.8f, 1, -1.8f, 3.8f, 1.2f);
                i.dot(3.8f, -1.2f, 1.7f);
                i.fill(1.8f, 1, 5.8f, 3.8f, 1.2f);
                break;
            case "online_players":
                i.ring(0, 0, 7, 1.4f);
                i.oval(-3.2f, -7, 3.2f, 7, 1.4f);
                i.line(-7, 0, 7, 0, 1.4f, col);
                i.line(-5.8f, -3.6f, 5.8f, -3.6f, 1, col);
                i.line(-5.8f, 3.6f, 5.8f, 3.6f, 1, col);
                break;
            case "online_native":
                i.fill(-6.5f, -7, 6.5f, -1.2f, 1.5f);
                i.fill(-6.5f, 1.2f, 6.5f, 7, 1.5f);
                i.cut(-4.6f, -4.7f, 0.6f, -3.5f, 0);
                i.cut(-4.6f, 3.5f, 0.6f, 4.7f, 0);
                i.pin(3.6f, -4.1f, 1.2f);
                i.pin(3.6f, 4.1f, 1.2f);
                break;
            case "online_direct":
                // Two machines and the cable between them: no server.
                i.fill(-8, -7, -1, -1.5f, 1.2f);
                i.cut(-6.6f, -5.6f, -2.4f, -2.9f, 0);
                i.fill(1, 1.5f, 8, 7, 1.2f);
                i.cut(2.4f, 2.9f, 6.6f, 5.6f, 0);
                i.line(-4.5f, -1.5f, -4.5f, 4.25f, 1.4f, col);
                i.line(-4.5f, 4.25f, 1, 4.25f, 1.4f, col);
                break;
            case "archon":
                i.dot(-3.7f, -3.8f, 2.6f);
                i.dot(3.7f, -3.8f, 2.6f);
                i.rect(-8, 0.6f, 8, 6.8f, 4, 1, col);
                i.cut(-0.5f, 0.6f, 0.5f, 3, 0);
                break;
            case "view_toggle":
                i.fill(-8, -6, 1.6f, 6, 1.5f);
                i.fill(3.2f, -6, 8, -0.8f, 1.2f);
                i.fill(3.2f, 0.8f, 8, 6, 1.2f);
                break;
            case "resilient":
                i.dot(0, 0, 7.6f);
                i.cut(-2.9f, -3.6f, -1, 3.6f, 0.5f);
                i.cut(1, -3.6f, 2.9f, 3.6f, 0.5f);
                break;
            case "ladder":
                i.rect(-4.5f, -7, 4.5f, 0.5f, 1, 5, col);
                i.ring(-5, -4.2f, 2.3f, 1.4f);
                i.ring(5, -4.2f, 2.3f, 1.4f);
                i.fill(-1, 0, 1, 4, 0);
                i.fill(-4.5f, 4, 4.5f, 6.5f, 1);
                break;
            case "leaderboards":
                i.fill(-8, -1, -2.9f, 7, 0.8f);
                i.fill(-2.4f, -4.6f, 2.4f, 7, 0.8f);
                i.fill(2.9f, 1.4f, 8, 7, 0.8f);
                i.dot(0, -7.3f, 1.6f);
                break;
            case "input":
                i.fill(-8.4f, -5, 8.4f, 5, 2);
                for (int row = 0; row < 2; row++) {
                    for (int k = 0; k < 4; k++) {
                        float x = -6.4f + k * 3.6f, y = -3.2f + row * 2.9f;
                        i.cut(x, y, x + 1.8f, y + 1.6f, 0);
                    }
                }
                i.cut(-3.6f, 2.6f, 3.6f, 3.6f, 0);
                break;
            case "glyphs":
                i.dot(0, 0, 7.8f);
                i.line(-3.2f, 4.2f, 0, -4.4f, 1.9f, hole);
                i.line(0, -4.4f, 3.2f, 4.2f, 1.9f, hole);
                i.line(-1.7f, 1.3f, 1.7f, 1.3f, 1.5f, hole);
                break;
            case "accounts_per_seat":
                i.fill(-8.4f, -6, 8.4f, 6, 2);
                i.pin(-3.8f, -1.6f, 2.1f);
                i.rect(-6.6f, 1.3f, -1, 4.2f, 2.5f, 0, hole);
                i.cut(1.2f, -2.6f, 6.4f, -1.4f, 0);
                i.cut(1.2f, 0.4f, 6.4f, 1.6f, 0);
                i.cut(1.2f, 3, 4.6f, 4.2f, 0);
                break;
            case "sync":
                i.dot(-3.8f, 1.4f, 3.6f);
                i.dot(0.6f, -1.4f, 4.8f);
                i.dot(4.6f, 1.8f, 3.2f);
                i.fill(-3.8f, 1.4f, 4.6f, 5, 0);
                i.line(0.4f, 4, 0.4f, -2.2f, 1.5f, hole);
                i.line(-2, 0.2f, 0.4f, -2.3f, 1.5f, hole);
                i.line(2.8f, 0.2f, 0.4f, -2.3f, 1.5f, hole);
                break;
            case "offline":
                i.line(0, -7.4f, 0, 5, 2.4f, col);
                i.dot(0, -7, 1.2f);
                i.poly(col, -8, 1.6f, -0.6f, -3, -0.6f, 0.4f, -8, 3.4f);
                i.poly(col, 8, 1.6f, 0.6f, -3, 0.6f, 0.4f, 8, 3.4f);
                i.poly(col, -3.6f, 7, -0.6f, 4.4f, -0.6f, 6, -3.6f, 7.8f);
                i.poly(col, 3.6f, 7, 0.6f, 4.4f, 0.6f, 6, 3.6f, 7.8f);
                break;
            case "coop_campaign":
                i.fill(-6.6f, -7.8f, -5, 7.8f, 0.5f);
                i.fill(-5.2f, -7.2f, 6.8f, 0.6f, 0);
                i.poly(hole, 6.9f, -7.3f, 3.2f, -3.3f, 6.9f, 0.7f);
                break;
            case "bot_training":
                i.fill(-5, -0.8f, 5, 0.8f, 0);
                i.fill(-8.2f, -3.4f, -6.4f, 3.4f, 0.6f);
                i.fill(-6, -5.4f, -3.8f, 5.4f, 0.8f);
                i.fill(6.4f, -3.4f, 8.2f, 3.4f, 0.6f);
                i.fill(3.8f, -5.4f, 6, 5.4f, 0.8f);
                break;
            case "mods":
                i.fill(-6.5f, -4, 4.5f, 7, 2);
                i.dot(-1, -5, 2.7f);
                i.dot(5.6f, 1.5f, 2.7f);
                i.pin(-1, 8, 2);
                break;
            case "warp":
                i.poly(col, 2.8f, -8.6f, -5.4f, 1.2f, 1.6f, 1.2f);
                i.poly(col, -2.8f, 8.6f, -1.6f, -1.2f, 5.4f, -1.2f);
                break;
            case "common_settings":
                float[][] sliders = {{-5, -3}, {0, 3.2f}, {5, -0.6f}};
                for (float[] s : sliders) {
                    i.line(-7.6f, s[0], 7.6f, s[0], 1.5f, col);
                    i.dot(s[1], s[0], 2.3f);
                }
                break;
            case "platforms_equal":
                i.fill(-8.4f, -6.6f, 4, 3, 1.5f);
                i.cut(-6.9f, -5.1f, 2.5f, 1.5f, 0.5f);
                i.fill(-3.2f, 3, -1.2f, 5.6f, 0);
                i.fill(-5.6f, 5.4f, 1.2f, 6.8f, 0.6f);
                i.cut(2.2f, -2.8f, 9.4f, 8.2f, 1.8f);
                i.fill(3.4f, -1.6f, 8.4f, 7.2f, 1.4f);
                i.cut(4.8f, 5.2f, 7, 5.9f, 0);
                break;
            default:
                i.dot(0, 0, 4);
        }
        p.setStyle(Paint.Style.FILL);
    }

    /** Drawing on the 18-unit grid around a centre. */
    private static final class Icon {
        final Canvas c;
        final Paint p;
        final float cx, cy, u;
        final int col, hole;

        Icon(Canvas c, Paint p, float cx, float cy, float u, int col, int hole) {
            this.c = c;
            this.p = p;
            this.cx = cx;
            this.cy = cy;
            this.u = u;
            this.col = col;
            this.hole = hole;
        }

        RectF r(float x0, float y0, float x1, float y1) {
            return new RectF(cx + x0 * u, cy + y0 * u, cx + x1 * u, cy + y1 * u);
        }

        void box(float x0, float y0, float x1, float y1, float rad, int color) {
            p.setStyle(Paint.Style.FILL);
            p.setColor(color);
            c.drawRoundRect(r(x0, y0, x1, y1), rad * u, rad * u, p);
        }

        void fill(float x0, float y0, float x1, float y1, float rad) {
            box(x0, y0, x1, y1, rad, col);
        }

        void cut(float x0, float y0, float x1, float y1, float rad) {
            box(x0, y0, x1, y1, rad, hole);
        }

        /** Rounded on top by `top`, at the bottom by `bottom`. */
        void rect(float x0, float y0, float x1, float y1, float top, float bottom, int color) {
            float t = top * u, b = bottom * u;
            Path path = new Path();
            path.addRoundRect(r(x0, y0, x1, y1), new float[] {t, t, t, t, b, b, b, b}, Path.Direction.CW);
            p.setStyle(Paint.Style.FILL);
            p.setColor(color);
            c.drawPath(path, p);
        }

        /** A rectangle outline, drawn inside its bounds. */
        void frame(float x0, float y0, float x1, float y1, float rad, float w) {
            p.setStyle(Paint.Style.STROKE);
            p.setStrokeWidth(Math.max(1, w * u));
            p.setColor(col);
            RectF rr = r(x0, y0, x1, y1);
            rr.inset(w * u / 2, w * u / 2);
            c.drawRoundRect(rr, rad * u, rad * u, p);
        }

        void dot(float x, float y, float rad) {
            p.setStyle(Paint.Style.FILL);
            p.setColor(col);
            c.drawCircle(cx + x * u, cy + y * u, rad * u, p);
        }

        void pin(float x, float y, float rad) {
            p.setStyle(Paint.Style.FILL);
            p.setColor(hole);
            c.drawCircle(cx + x * u, cy + y * u, rad * u, p);
        }

        void ring(float x, float y, float rad, float w) {
            p.setStyle(Paint.Style.STROKE);
            p.setStrokeWidth(Math.max(1, w * u));
            p.setColor(col);
            c.drawCircle(cx + x * u, cy + y * u, rad * u, p);
        }

        void oval(float x0, float y0, float x1, float y1, float w) {
            p.setStyle(Paint.Style.STROKE);
            p.setStrokeWidth(Math.max(1, w * u));
            p.setColor(col);
            c.drawOval(r(x0, y0, x1, y1), p);
        }

        void line(float x0, float y0, float x1, float y1, float w, int color) {
            p.setStyle(Paint.Style.STROKE);
            p.setStrokeWidth(Math.max(1, w * u));
            p.setColor(color);
            c.drawLine(cx + x0 * u, cy + y0 * u, cx + x1 * u, cy + y1 * u, p);
        }

        /** A filled polygon through (x, y) pairs. */
        void poly(int color, float... xy) {
            Path path = new Path();
            path.moveTo(cx + xy[0] * u, cy + xy[1] * u);
            for (int k = 2; k + 1 < xy.length; k += 2) path.lineTo(cx + xy[k] * u, cy + xy[k + 1] * u);
            path.close();
            p.setStyle(Paint.Style.FILL);
            p.setColor(color);
            c.drawPath(path, p);
        }
    }

    /** A feature icon as a view (the game page's list). */
    static final class IconView extends View {
        private final String key;
        private final int color, hole;
        private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);

        IconView(Context ctx, String key, int color, int hole) {
            super(ctx);
            this.key = key;
            this.color = color;
            this.hole = hole;
        }

        @Override
        protected void onMeasure(int w, int h) {
            int s = Ui.dp(20);
            setMeasuredDimension(s, s);
        }

        @Override
        protected void onDraw(Canvas c) {
            icon(c, p, key, getWidth() / 2f, getHeight() / 2f, Ui.dp(18), color, hole);
        }
    }
}
