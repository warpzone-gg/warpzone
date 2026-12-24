package gg.warpzone.launcher;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.security.MessageDigest;

final class Util {
    /**
     * A published time (ISO, UTC) as date and time of day in this device's
     * time zone and the language shown now ("24. Dezember 2026, 17:44"):
     * some games publish several versions a day. Anything else stays its date.
     */
    static String dateTime(String iso) {
        try {
            java.time.ZonedDateTime t = java.time.Instant.parse(iso).atZone(java.time.ZoneId.systemDefault());
            return java.time.format.DateTimeFormatter.ofLocalizedDateTime(java.time.format.FormatStyle.LONG, java.time.format.FormatStyle.SHORT)
                    .withLocale(java.util.Locale.forLanguageTag(Tr.language())).format(t);
        } catch (Exception e) {
            return iso.split("T")[0];
        }
    }

    private Util() {
    }

    static byte[] readAll(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] buf = new byte[16384];
        int n;
        while ((n = in.read(buf)) > 0) out.write(buf, 0, n);
        return out.toByteArray();
    }

    static byte[] readAll(File f) throws IOException {
        try (InputStream in = new FileInputStream(f)) {
            return readAll(in);
        }
    }

    static String sha256(File f) throws Exception {
        MessageDigest md = MessageDigest.getInstance("SHA-256");
        try (InputStream in = new FileInputStream(f)) {
            byte[] buf = new byte[65536];
            int n;
            while ((n = in.read(buf)) > 0) md.update(buf, 0, n);
        }
        return hex(md.digest());
    }

    static String hex(byte[] b) {
        StringBuilder sb = new StringBuilder();
        for (byte x : b) sb.append(String.format("%02x", x));
        return sb.toString();
    }

    /** Hex to bytes, or null when it is not hex. */
    static byte[] unhex(String s) {
        s = s.trim();
        if (s.length() % 2 != 0) return null;
        byte[] b = new byte[s.length() / 2];
        for (int i = 0; i < b.length; i++) {
            int hi = Character.digit(s.charAt(2 * i), 16), lo = Character.digit(s.charAt(2 * i + 1), 16);
            if (hi < 0 || lo < 0) return null;
            b[i] = (byte) (hi * 16 + lo);
        }
        return b;
    }

    /** The hash a `sha256sum` file lists for `name`, or null. */
    static String checksumFor(String sums, String name) {
        for (String line : sums.split("\n")) {
            String[] p = line.trim().split("\\s+");
            if (p.length == 2 && (p[1].equals(name) || p[1].equals("*" + name))) return p[0].toLowerCase();
        }
        return null;
    }

    /**
     * Whether version `a` is newer than `b` ("0.1.10" > "0.1.9"; a leading
     * "v" and build metadata after "+" are ignored). Pre-releases follow
     * semver 2.0 section 11: older than the same plain version, compared
     * per dot-separated identifier, numeric ones numerically and below
     * alphanumeric ones ("0.2.5-wz.26" > "0.2.5-wz.25" > "0.2.5-wz.9").
     */
    static boolean newer(String a, String b) {
        if (a == null || b == null) return false;
        int[] x = nums(a), y = nums(b);
        for (int i = 0; i < Math.max(x.length, y.length); i++) {
            int p = i < x.length ? x[i] : 0, q = i < y.length ? y[i] : 0;
            if (p != q) return p > q;
        }
        String preA = pre(a), preB = pre(b);
        if (preA.isEmpty() || preB.isEmpty()) return preA.isEmpty() && !preB.isEmpty();
        String[] u = preA.split("\\."), w = preB.split("\\.");
        for (int i = 0; i < Math.min(u.length, w.length); i++) {
            int c = ident(u[i], w[i]);
            if (c != 0) return c > 0;
        }
        return u.length > w.length;
    }

    /** The pre-release part of a version ("wz.26" of "0.2.5-wz.26+b1"), "" for none. */
    private static String pre(String v) {
        v = strip(v);
        int plus = v.indexOf('+');
        if (plus >= 0) v = v.substring(0, plus);
        int dash = v.indexOf('-');
        return dash >= 0 ? v.substring(dash + 1) : "";
    }

    private static int ident(String p, String q) {
        boolean np = !p.isEmpty() && p.matches("[0-9]+"), nq = !q.isEmpty() && q.matches("[0-9]+");
        if (np && nq) {
            String s = p.replaceFirst("^0+(?=.)", ""), t = q.replaceFirst("^0+(?=.)", "");
            return s.length() != t.length() ? Integer.compare(s.length(), t.length()) : s.compareTo(t);
        }
        if (np != nq) return np ? -1 : 1;
        return p.compareTo(q);
    }

    private static String strip(String v) {
        v = v.trim();
        return v.startsWith("v") ? v.substring(1) : v;
    }

    private static String core(String v) {
        v = strip(v);
        int cut = v.length();
        for (char c : new char[] {'-', '+'}) {
            int i = v.indexOf(c);
            if (i >= 0 && i < cut) cut = i;
        }
        return v.substring(0, cut);
    }

    private static int[] nums(String v) {
        String[] p = core(v).split("\\.");
        int[] out = new int[p.length];
        for (int i = 0; i < p.length; i++) {
            try {
                out[i] = Integer.parseInt(p[i].replaceAll("[^0-9].*$", ""));
            } catch (NumberFormatException e) {
                out[i] = 0;
            }
        }
        return out;
    }

    /** Unix seconds as the device shows a date. */
    static String date(long unixSeconds) {
        return java.text.DateFormat.getDateInstance(java.text.DateFormat.MEDIUM, java.util.Locale.forLanguageTag(Tr.language())).format(new java.util.Date(unixSeconds * 1000));
    }

    static String mb(long bytes) {
        return bytes >= 1024 * 1024 ? String.format("%.1f MB", bytes / 1048576.0) : (bytes / 1024) + " KB";
    }

    static String cut(String s, int max) {
        if (s == null) return "";
        return s.length() <= max ? s : s.substring(0, max);
    }

    /**
     * Markdown release notes for a TextView: headings and **bold** in bold,
     * bullets as •, links shown by their label, `code` as is.
     */
    static CharSequence rich(String md) {
        android.text.SpannableStringBuilder sb = new android.text.SpannableStringBuilder();
        if (md == null) return sb;
        // Hand-wrapped notes: a line continuing the one before (no bullet, no heading) joins it,
        // so the text uses the whole width.
        java.util.List<String> lines = new java.util.ArrayList<>();
        for (String line : md.trim().split("\n")) {
            String b = line.trim();
            String prev = lines.isEmpty() ? "" : lines.get(lines.size() - 1).trim();
            boolean cont = !b.isEmpty() && !b.startsWith("- ") && !b.startsWith("* ") && !b.startsWith("#")
                    && !prev.isEmpty() && !prev.startsWith("#");
            if (cont) lines.set(lines.size() - 1, lines.get(lines.size() - 1) + " " + b);
            else lines.add(line);
        }
        for (String line : lines) {
            boolean heading = line.matches("^#+\\s.*");
            String l = line.replaceAll("^#+\\s*", "").replaceAll("^(\\s*)[*-]\\s+", "$1• ")
                    .replaceAll("\\[([^\\]]*)\\]\\([^)]*\\)", "$1").replace("`", "");
            int lineStart = sb.length();
            int i = 0;
            boolean bold = false;
            int boldStart = 0;
            while (i < l.length()) {
                int j = l.indexOf("**", i);
                if (j < 0) j = l.length();
                sb.append(l, i, j);
                if (j < l.length()) {
                    if (bold) sb.setSpan(new android.text.style.StyleSpan(android.graphics.Typeface.BOLD), boldStart, sb.length(), 0);
                    else boldStart = sb.length();
                    bold = !bold;
                }
                i = j + 2;
            }
            if (heading) sb.setSpan(new android.text.style.StyleSpan(android.graphics.Typeface.BOLD), lineStart, sb.length(), 0);
            sb.append('\n');
        }
        while (sb.length() > 0 && sb.charAt(sb.length() - 1) == '\n') sb.delete(sb.length() - 1, sb.length());
        return sb;
    }

    /** Markdown release notes as plain text: no #, *, links shown by their label. */
    static String plain(String md) {
        if (md == null) return "";
        StringBuilder sb = new StringBuilder();
        for (String line : md.split("\n")) {
            String l = line.replaceAll("^#+\\s*", "").replaceAll("^\\s*[*-]\\s+", "• ")
                    .replaceAll("\\[([^\\]]*)\\]\\([^)]*\\)", "$1").replace("**", "").replace("`", "");
            sb.append(l).append('\n');
        }
        return sb.toString().trim();
    }
}
