package gg.warpzone.launcher;

import android.app.Activity;
import android.app.AlertDialog;
import android.graphics.Typeface;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;

/**
 * Controller codes (2026-11-04): every code is also a sequence of
 * controller buttons — D-pad ↑ → ↓ ← and A B X Y — that can be entered with a
 * gamepad (or by touch). The same code in another notation: the code as a
 * base-31 number written in base 8, most significant press first. Must match
 * crates/protocol/src/names.rs (to_pad / from_pad; its test pins K7QM3X).
 */
final class PadCode {
    static final String ALPHABET = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    static final String[] SYMBOLS = {"↑", "→", "↓", "←", "A", "B", "X", "Y"};
    /** Face-button colours as the launcher's glyphs (A green, B red, X blue, Y yellow). */
    private static final int[] COLORS = {0xffaaaac8, 0xffaaaac8, 0xffaaaac8, 0xffaaaac8, 0xff58c460, 0xffe85454, 0xff508cf0, 0xfff0c43c};
    static final int ROOM = 6, LINK = 8, FRIEND = 12;

    private PadCode() {
    }

    /** Presses for a code of `len` characters: smallest n with 8^n ≥ 31^len. */
    static int padLen(int len) {
        return (int) Math.ceil(len * (Math.log(31) / Math.log(2)) / 3.0 - 1e-9);
    }

    /** The presses (0–7) of a code, or null. */
    static int[] toPad(String code) {
        code = code.replaceAll("[\\s-]", "").toUpperCase();
        if (code.isEmpty() || code.length() > 12) return null;
        long n = 0;
        for (int i = 0; i < code.length(); i++) {
            int d = ALPHABET.indexOf(code.charAt(i));
            if (d < 0) return null;
            n = n * 31 + d;
        }
        int[] out = new int[padLen(code.length())];
        for (int i = out.length - 1; i >= 0; i--) {
            out[i] = (int) (n % 8);
            n /= 8;
        }
        return out;
    }

    /** The code of `len` characters the presses stand for, or null. */
    static String fromPad(List<Integer> pad, int len) {
        if (pad.size() != padLen(len)) return null;
        java.math.BigInteger n = java.math.BigInteger.ZERO, eight = java.math.BigInteger.valueOf(8);
        for (int s : pad) n = n.multiply(eight).add(java.math.BigInteger.valueOf(s & 7));
        java.math.BigInteger base = java.math.BigInteger.valueOf(31);
        if (n.compareTo(base.pow(len)) >= 0) return null;
        long v = n.longValue();
        char[] out = new char[len];
        for (int i = len - 1; i >= 0; i--) {
            out[i] = ALPHABET.charAt((int) (v % 31));
            v /= 31;
        }
        return new String(out);
    }

    private static TextView glyph(Activity a, int s, float sizeDp) {
        TextView t = new TextView(a);
        t.setText(SYMBOLS[s & 7]);
        t.setTextColor(0xffffffff);
        t.setTypeface(Typeface.DEFAULT_BOLD);
        t.setTextSize(sizeDp * 0.42f);
        t.setGravity(Gravity.CENTER);
        t.setIncludeFontPadding(false);
        t.setBackground(Ui.round(0xff26263a, sizeDp / 2, COLORS[s & 7]));
        return t;
    }

    /** The code's buttons as a row of glyphs, groups of five; null if it is no code. */
    static View show(Activity a, String code) {
        int[] p = toPad(code);
        if (p == null) return null;
        LinearLayout row = Ui.row();
        row.setContentDescription(Tr.t("The same code as controller buttons"));
        int size = 26;
        for (int i = 0; i < p.length; i++) {
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(Ui.dp(size), Ui.dp(size));
            lp.rightMargin = Ui.dp(i % 5 == 4 ? 12 : 3);
            row.addView(glyph(a, p[i], size), lp);
        }
        android.widget.HorizontalScrollView hs = new android.widget.HorizontalScrollView(a);
        hs.setHorizontalScrollBarEnabled(false);
        hs.setFocusable(false);
        hs.addView(row);
        return hs;
    }

    private static int symbolOf(int keyCode) {
        switch (keyCode) {
            case KeyEvent.KEYCODE_DPAD_UP: return 0;
            case KeyEvent.KEYCODE_DPAD_RIGHT: return 1;
            case KeyEvent.KEYCODE_DPAD_DOWN: return 2;
            case KeyEvent.KEYCODE_DPAD_LEFT: return 3;
            case KeyEvent.KEYCODE_BUTTON_A: return 4;
            case KeyEvent.KEYCODE_BUTTON_B: return 5;
            case KeyEvent.KEYCODE_BUTTON_X: return 6;
            case KeyEvent.KEYCODE_BUTTON_Y: return 7;
            default: return -1;
        }
    }

    /**
     * A dialog to enter a code of `len` characters with the controller's
     * buttons (Select deletes, Start cancels) or by tapping them; `done` gets
     * the decoded code.
     */
    static void enter(final Activity a, final int len, final Consumer<String> done) {
        final int presses = padLen(len);
        final List<Integer> got = new ArrayList<>();
        LinearLayout box = Ui.column();
        box.setPadding(Ui.dp(20), Ui.dp(8), Ui.dp(20), Ui.dp(4));
        box.addView(Ui.text(Tr.f("Press the {0} buttons of the code: D-pad and A, B, X, Y. Select deletes, Start cancels. Or tap them below.", presses), 14, Ui.MUTED), Ui.fill());
        final LinearLayout slots = Ui.row();
        android.widget.HorizontalScrollView hs = new android.widget.HorizontalScrollView(a);
        hs.setHorizontalScrollBarEnabled(false);
        hs.setFocusable(false);
        hs.addView(slots);
        Ui.add(box, hs, Ui.fill(), 0, 0);
        ((LinearLayout.LayoutParams) hs.getLayoutParams()).topMargin = Ui.dp(12);
        final TextView error = Ui.text("", 13, Ui.WARN);
        Ui.add(box, error, Ui.fill(), 0, 4);
        LinearLayout pads = Ui.row();
        pads.setGravity(Gravity.CENTER);
        final AlertDialog[] dlg = {null};
        final Runnable redraw = () -> {
            slots.removeAllViews();
            for (int i = 0; i < presses; i++) {
                View v;
                if (i < got.size()) {
                    v = glyph(a, got.get(i), 28);
                } else {
                    v = new View(a);
                    v.setBackground(Ui.round(0, 14, Ui.LINE));
                }
                LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(Ui.dp(28), Ui.dp(28));
                lp.rightMargin = Ui.dp(i % 5 == 4 ? 12 : 3);
                slots.addView(v, lp);
            }
        };
        final Consumer<Integer> press = s -> {
            if (s < 0) {
                if (!got.isEmpty()) got.remove(got.size() - 1);
            } else {
                error.setText("");
                got.add(s);
                if (got.size() == presses) {
                    String code = PadCode.fromPad(got, len);
                    got.clear();
                    if (code == null) {
                        error.setText(Tr.t("These buttons are no code — check them and start again."));
                    } else {
                        dlg[0].dismiss();
                        done.accept(code);
                        return;
                    }
                }
            }
            redraw.run();
        };
        for (int s = 0; s < 8; s++) {
            final int sym = s;
            TextView g = glyph(a, s, 40);
            // Not focusable: the D-pad is part of the code, not for moving between these.
            g.setFocusable(false);
            g.setClickable(true);
            g.setOnClickListener(v -> press.accept(sym));
            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(Ui.dp(40), Ui.dp(40));
            lp.rightMargin = Ui.dp(s == 3 ? 18 : 5);
            pads.addView(g, lp);
        }
        Ui.add(box, pads, Ui.fill(), 0, 0);
        ((LinearLayout.LayoutParams) pads.getLayoutParams()).topMargin = Ui.dp(14);
        TextView del = Ui.smallButton("⌫ " + Tr.t("Delete"), v -> press.accept(-1));
        del.setFocusable(false);
        LinearLayout.LayoutParams dlp = Ui.wrap();
        dlp.topMargin = Ui.dp(10);
        dlp.gravity = Gravity.END;
        box.addView(del, dlp);
        redraw.run();
        dlg[0] = new AlertDialog.Builder(a).setTitle(Tr.t("Enter a code with the controller")).setView(box)
                .setNegativeButton(Tr.t("Cancel"), null).create();
        dlg[0].setOnKeyListener((d, code, e) -> {
            int s = symbolOf(code);
            boolean del2 = code == KeyEvent.KEYCODE_BUTTON_SELECT || code == KeyEvent.KEYCODE_DEL;
            boolean cancel = code == KeyEvent.KEYCODE_BUTTON_START;
            if (s < 0 && !del2 && !cancel) return false;
            if (e.getAction() == KeyEvent.ACTION_UP && e.getRepeatCount() == 0 && !e.isCanceled()) {
                if (cancel) d.dismiss();
                else press.accept(del2 ? -1 : s);
            }
            return true;
        });
        dlg[0].show();
        // The dialog's own Cancel button would take the D-pad focus: the
        // controller cancels with Start instead.
        android.widget.Button neg = dlg[0].getButton(AlertDialog.BUTTON_NEGATIVE);
        if (neg != null) {
            neg.setFocusable(false);
            // A button like the dialog's Delete, not a bare text link.
            neg.setBackground(Ui.pressable(Ui.round(Ui.BUTTON, 10, 0), 10));
            neg.setTextColor(Ui.TEXT);
            neg.setPadding(Ui.dp(18), Ui.dp(8), Ui.dp(18), Ui.dp(8));
        }
    }
}
