package gg.warpzone.launcher;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

/**
 * The launcher's own words in the player's language (2026-12-06): the same
 * six languages and the same order as the desktop launcher and the games
 * (warpzone_kit::i18n) — the common setting `language` of the player playing
 * on this device, then the system's language, then English.
 *
 * The English text in the code is the key: `android/assets/i18n/<lang>.json`
 * maps it to the translation, and a text a catalog lacks stays English.
 * `{0}`, `{1}`… are the arguments of {@link #f}. A plural ({@link #n}) has
 * two English keys; Russian gives its "other" form as [few, many].
 * android/i18n-check.py (run by build.sh) keeps every catalog complete.
 */
final class Tr {
    private Tr() {
    }

    /** The catalogs this launcher has, as warpzone_kit::i18n::LANGUAGES. */
    static final String[] LANGUAGES = {"en", "de", "fr", "es", "zh-Hans", "ru"};

    private static String lang = "en";
    private static JSONObject catalog = new JSONObject();
    private static String loaded = "";

    /** The language shown now. */
    static String language() {
        return lang;
    }

    /**
     * Show the language of the current player's common setting from now on:
     * after it changed, after a player switch, and at the start. True when it
     * is another language than before.
     */
    static boolean follow() {
        String before = lang;
        lang = pick(CommonSettings.get().optString("language", "auto"), Locale.getDefault().toLanguageTag());
        if (!lang.equals(loaded)) {
            loaded = lang;
            catalog = load(lang);
        }
        return !lang.equals(before);
    }

    /** The first of setting, system and English we have a catalog for. */
    static String pick(String setting, String system) {
        String s = setting == null || setting.isEmpty() || setting.equals("auto") ? null : serving(normalise(setting));
        if (s != null) return s;
        s = serving(normalise(system));
        return s != null ? s : "en";
    }

    /** "de_AT" → "de-AT"; Chinese → zh-Hans or zh-Hant. */
    static String normalise(String tag) {
        if (tag == null) return null;
        String t = tag.trim().replace('_', '-');
        if (t.isEmpty() || t.equalsIgnoreCase("und")) return null;
        String[] p = t.split("-");
        if (!p[0].equalsIgnoreCase("zh")) return t;
        boolean traditional = false, script = false;
        for (int i = 1; i < p.length; i++) {
            if (p[i].equalsIgnoreCase("Hant")) traditional = script = true;
            if (p[i].equalsIgnoreCase("Hans")) script = true;
        }
        if (!script) for (int i = 1; i < p.length; i++) traditional |= p[i].matches("(?i)TW|HK|MO");
        return traditional ? "zh-Hant" : "zh-Hans";
    }

    /** Our catalog for `tag`: itself, or `de` for `de-AT`. Simplified and Traditional Chinese do not stand in for each other. */
    private static String serving(String tag) {
        if (tag == null) return null;
        for (String l : LANGUAGES) if (l.equalsIgnoreCase(tag)) return l;
        String base = tag.split("-")[0].toLowerCase(Locale.ROOT);
        if (base.equals("zh")) return null;
        for (String l : LANGUAGES) if (l.equals(base)) return l;
        return null;
    }

    private static JSONObject load(String l) {
        if (l.equals("en") || WzApp.app == null) return new JSONObject();
        try (InputStream in = WzApp.app.getAssets().open("i18n/" + l + ".json")) {
            ByteArrayOutputStream b = new ByteArrayOutputStream();
            byte[] buf = new byte[16384];
            for (int n; (n = in.read(buf)) > 0; ) b.write(buf, 0, n);
            return new JSONObject(new String(b.toByteArray(), StandardCharsets.UTF_8));
        } catch (Exception e) {
            WzApp.reportBug("catalog " + l, e);
            return new JSONObject();
        }
    }

    /** The text of `en` in the language shown. */
    static String t(String en) {
        String s = catalog.optString(en, "");
        return s.isEmpty() ? en : s;
    }

    /** `en` as it is: marks a text translated later (with {@link #t}) for android/i18n-check.py. */
    static String k(String en) {
        return en;
    }

    /** {@link #t} with `{0}`, `{1}`… filled in. */
    static String f(String en, Object... args) {
        return fill(t(en), args);
    }

    /**
     * A count: `one` (English singular) or `other`, with `{0}` the count and
     * `{1}`… the further arguments.
     */
    static String n(long count, String one, String other, Object... more) {
        Object[] args = new Object[more.length + 1];
        args[0] = count;
        System.arraycopy(more, 0, args, 1, more.length);
        String s;
        if (lang.equals("ru")) {
            long d = count % 10, h = count % 100;
            if (d == 1 && h != 11) s = t(one);
            else {
                JSONArray a = catalog.optJSONArray(other);
                boolean few = d >= 2 && d <= 4 && (h < 12 || h > 14);
                s = a != null && a.length() == 2 ? a.optString(few ? 0 : 1) : t(other);
            }
        } else if (lang.equals("zh-Hans")) {
            s = t(other);
        } else {
            s = count == 1 || (lang.equals("fr") && count == 0) ? t(one) : t(other);
        }
        return fill(s, args);
    }

    private static String fill(String s, Object[] args) {
        for (int i = 0; i < args.length; i++) s = s.replace("{" + i + "}", String.valueOf(args[i]));
        return s;
    }
}
