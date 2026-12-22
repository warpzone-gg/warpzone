package __ANDROID_PACKAGE__;

import android.app.NativeActivity;
import android.content.Intent;
import android.os.Bundle;
import android.system.ErrnoException;
import android.system.Os;

import java.io.File;

/**
 * The game is libgame.so; this only hands it what the Warpzone launcher passed
 * in the intent (docs/integration.md, Android), as environment variables, before
 * the library loads: Android has no command line.
 */
public class MainActivity extends NativeActivity {
    private void set(String name, String value) {
        try {
            if (value != null) Os.setenv(name, value, true);
        } catch (ErrnoException ignored) {
        }
    }

    @Override
    protected void onCreate(Bundle state) {
        Intent intent = getIntent();
        // Android has neither HOME nor a working directory to find it by.
        File home = new File(getFilesDir(), "warpzone");
        home.mkdirs();
        set("WARPZONE_HOME", home.getPath());
        set("WARPZONE_SERVER", intent.getStringExtra("warpzone.server"));
        set("WARPZONE_IDENTITY", intent.getStringExtra("warpzone.identity"));
        if (intent.getBooleanExtra("warpzone.launched", false)) set("WARPZONE_LAUNCHED", "1");
        String[] args = intent.getStringArrayExtra("warpzone.args");
        // Always set, also empty: a start without arguments leaves none of the last one's.
        set("WARPZONE_ARGS", args != null ? String.join("\n", args) : "");
        // The games the warp menu can switch to (the launcher's list; also in
        // the arguments of a warp start as --warpzone-games=).
        set("WARPZONE_GAMES", intent.getStringExtra("warpzone.games"));
        // Vanilla mode (the launcher's Vanilla button): the game as the original looked.
        set("WARPZONE_VANILLA", vanilla(intent) ? "1" : "0");
        super.onCreate(state);
    }

    private static boolean vanilla(Intent intent) {
        if (intent.getBooleanExtra("warpzone.vanilla", false)) return true;
        String[] args = intent.getStringArrayExtra("warpzone.args");
        if (args != null) for (String a : args) if (a.equals("--warpzone-vanilla")) return true;
        return false;
    }

    @Override
    protected void onNewIntent(Intent intent) {
        // The launcher restarts a running game into a room.
        super.onNewIntent(intent);
        boolean was = vanilla(getIntent());
        setIntent(intent);
        if (intent.hasExtra("warpzone.launched") && vanilla(intent) != was) {
            // The game reads vanilla mode once per process (vanilla::active):
            // Vanilla and back start it anew.
            startActivity(new Intent(intent).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
            finish();
            Runtime.getRuntime().exit(0);
            return;
        }
        recreate();
    }
}
