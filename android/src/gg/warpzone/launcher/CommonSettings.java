package gg.warpzone.launcher;

import org.json.JSONObject;

/**
 * Settings for all games on Android (2026-11-16): the same JSON as the
 * desktop launcher's `<data>/settings.json` (warpzone_kit::settings), kept
 * per player in {@link WzApp#playerPrefs()} and passed to every game start
 * as the string extra `warpzone.settings` — an Android game cannot read
 * another app's files. Display and resolution mean nothing on Android: they
 * keep their defaults (or what a newer launcher wrote). Keys this launcher
 * does not know are kept. Never set = no extra.
 */
final class CommonSettings {
    private CommonSettings() {}

    static final String KEY = "common_settings";

    /** Languages offered (tag, name), as crates/launcher's LANGUAGES. Warpzone itself shows {@link Tr#LANGUAGES}, the rest English. */
    static final String[][] LANGUAGES = {
            {"auto", Tr.k("Automatic (the system's language)")}, {"en", "English"}, {"de", "Deutsch"},
            {"fr", "Français"}, {"es", "Español"}, {"it", "Italiano"}, {"pt-BR", "Português (Brasil)"},
            {"nl", "Nederlands"}, {"pl", "Polski"}, {"sv", "Svenska"}, {"cs", "Čeština"},
            {"tr", "Türkçe"}, {"ru", "Русский"}, {"zh-Hans", "简体中文"}, {"zh-Hant", "繁體中文"},
    };

    /** Whether the player ever set them (otherwise games get no extra). */
    static boolean isSet() {
        return WzApp.playerPrefs().contains(KEY);
    }

    /** The settings with every known key filled in (defaults where unset). */
    static JSONObject get() {
        JSONObject o;
        try {
            o = new JSONObject(WzApp.playerPrefs().getString(KEY, "{}"));
        } catch (Exception e) {
            o = new JSONObject();
        }
        try {
            if (!o.has("display")) o.put("display", "borderless");
            if (!o.has("resolution")) o.put("resolution", "desktop");
            if (!(o.opt("vsync") instanceof Boolean)) o.put("vsync", true);
            JSONObject v = o.optJSONObject("volume");
            if (v == null) v = new JSONObject();
            if (!v.has("master")) v.put("master", 1.0);
            if (!v.has("music")) v.put("music", 0.8);
            if (!v.has("effects")) v.put("effects", 1.0);
            o.put("volume", v);
            String lang = o.optString("language", "").trim();
            o.put("language", lang.isEmpty() ? "auto" : lang);
        } catch (Exception ignored) {
        }
        return o;
    }

    static void save(JSONObject o) {
        WzApp.playerPrefs().edit().putString(KEY, o.toString()).apply();
    }

    static float volume(String which) {
        double d = get().optJSONObject("volume").optDouble(which, 1.0);
        return (float) Math.max(0, Math.min(1, d));
    }

    static void setVolume(String which, float value) {
        JSONObject o = get();
        try {
            o.getJSONObject("volume").put(which, Math.round(Math.max(0, Math.min(1, value)) * 100) / 100.0);
        } catch (Exception ignored) {
        }
        save(o);
    }

    static void put(String key, Object value) {
        JSONObject o = get();
        try {
            o.put(key, value);
        } catch (Exception ignored) {
        }
        save(o);
    }

    static String languageName(String tag) {
        for (String[] l : LANGUAGES) if (l[0].equals(tag)) return Tr.t(l[1]);
        return tag;
    }

    /** The extra `warpzone.settings`, or null when the player never set them. */
    static String extra() {
        return isSet() ? get().toString() : null;
    }
}
