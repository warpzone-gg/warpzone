/* Seamless warp from C (docs/kit.md#seamless-switching): one program that is
 * both games. Run without arguments it is game A ("demo-a"): it plays frames,
 * starts itself as game B ("demo-b") in standby through a stand-in launcher,
 * hands over once B is ready, saves "in the background" and exits. Started
 * by the launcher with the hand-off it is game B: hidden until told, then it
 * plays and shows A's saving. Offline; exits non-zero when something is off.
 *   make seamless && WARPZONE_HOME=$(mktemp -d) ./seamless */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include "warpzone.h"

#define CHECK(c) do { if (!(c)) { fprintf(stderr, "failed: %s (%s)\n", #c, wz_last_error()); return 1; } } while (0)

static void sleep_ms(int ms) {
    struct timespec t = { ms / 1000, (ms % 1000) * 1000000L };
    nanosleep(&t, NULL);
}

static int game_b(wz_warp_standby *sb) {
    /* Hidden: no window shown, no sound, no input. */
    while (wz_warp_standby_previous_save_pending(sb)) {
        wz_warp_standby_report(sb, "waiting_for_save", "", -1);
        sleep_ms(50);
    }
    wz_warp_standby_report(sb, "loading", "", -1);
    sleep_ms(300);                       /* load the players' last save of B */
    wz_warp_standby_report(sb, "connecting", "", 0.5f);
    sleep_ms(200);                       /* join B's room */
    wz_warp_standby_ready(sb);           /* paused at the first frame */
    for (int i = 0; ; i++) {
        int o = wz_warp_standby_poll(sb);
        if (o == 1) break;
        if (o == 2) { wz_warp_standby_free(sb); return 0; } /* aborted: exit quietly */
        CHECK(i < 2000);
        sleep_ms(5);
    }
    /* Show the window, take input and sound, unpause. */
    wz_warp_standby_active(sb);
    printf("B: took over\n");
    char line[256];
    int seen = 0;
    for (int f = 0; f < 600; f++) {     /* B's frames */
        wz_warp_standby_poll(sb);
        wz_warp_standby_status_line(sb, line, sizeof line);
        if (line[0] && !seen) printf("B status: %s\n", line);
        if (line[0]) seen = 1;
        if (!line[0] && seen) break;
        sleep_ms(16);
    }
    CHECK(seen);
    printf("B: playing alone\n");
    wz_warp_standby_free(sb);
    return 0;
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    CHECK(wz_warp_seamless_declare("demo-b", "1.0") == 0); /* this build can start in standby */
    wz_warp_standby *sb = wz_warp_standby_open(argc, (const char *const *)argv, "demo-b");
    if (sb) return game_b(sb);

    /* Game A. The stand-in launcher: `launcher --warp demo-b --handoff <file>`. */
    const char *home = getenv("WARPZONE_HOME");
    CHECK(home && *home);
    char script[1024], path[512];
    snprintf(path, sizeof path, "%s/launcher.sh", home);
    snprintf(script, sizeof script, "#!/bin/sh\nexec '%s' --warpzone-warp --warpzone-handoff \"$4\" &\n", argv[0]);
    FILE *f = fopen(path, "w");
    CHECK(f);
    fputs(script, f);
    fclose(f);
    char cmd[600];
    snprintf(cmd, sizeof cmd, "chmod +x '%s'", path);
    CHECK(system(cmd) == 0);
    setenv("WARPZONE_LAUNCHER", path, 1);

    CHECK(wz_warp_seamless_supported("demo-b"));
    wz_warp_out *o = wz_warp_out_begin("demo-a", "demo-b", "[{\"account\":\"primary\",\"device\":\"keyboard\",\"seat\":0}]", NULL, NULL);
    CHECK(o);
    char line[256];
    int frames = 0;
    for (;;) {
        int p = wz_warp_out_poll(o);
        if (p == 1) wz_warp_out_take_over(o);
        if (p == 2) break;
        if (p < 0) { wz_warp_out_error(o, line, sizeof line); fprintf(stderr, "switch failed: %s\n", line); return 1; }
        frames++;                        /* gameplay goes on */
        wz_warp_out_status_line(o, line, sizeof line);
        if (frames % 10 == 1 && line[0]) printf("A status: %s\n", line);
        CHECK(frames < 1000);
        sleep_ms(16);
    }
    printf("A: %d frames while B loaded; hidden now, saving\n", frames);
    wz_warp_out_saving(o, "", -1);
    for (int i = 0; i < 40; i++) { wz_warp_out_poll(o); sleep_ms(16); } /* the save */
    wz_warp_out_done(o);
    printf("A: saved, exiting\n");
    CHECK(frames > 20);
    return 0;
}
