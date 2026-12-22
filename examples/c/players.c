/*
 * players.c — accounts per seat and sync with libwarpzone.
 *
 *   ./players                  list the accounts on this machine
 *   ./players new <name>       a new account (works offline; the name is claimed when online)
 *   ./players play <id>        as that account: fetch progress, play one "level", ask to upload
 *
 * Build: see examples/c/Makefile. Game id "demo" (WZ_GAME overrides).
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "warpzone.h"

static const char *game(void) { return getenv("WZ_GAME") ? getenv("WZ_GAME") : "demo"; }

/* Print a library string and free it; on NULL the error. */
static int show(const char *what, char *json) {
    if (!json) {
        fprintf(stderr, "%s: %s\n", what, wz_last_error());
        return 1;
    }
    printf("%s: %s\n", what, json);
    wz_string_free(json);
    return 0;
}

static int ask(const char *question) {
    char line[16];
    printf("%s [y/N] ", question);
    fflush(stdout);
    return fgets(line, sizeof line, stdin) && (line[0] == 'y' || line[0] == 'Y');
}

int main(int argc, char **argv) {
    const char *server = getenv("WARPZONE_SERVER");
    setvbuf(stdout, NULL, _IOLBF, 0);
    if (argc < 2) {
        int n = wz_accounts_count();
        for (int i = 0; i < n; i++) {
            char *a = wz_accounts_get(i);
            if (a) { printf("%d: %s\n", i, a); wz_string_free(a); }
        }
        return n < 0;
    }
    if (!strcmp(argv[1], "new") && argc > 2) {
        if (show("created", wz_accounts_create(argv[2]))) return 1;
        return show("register", wz_accounts_reconcile(server));
    }
    if (strcmp(argv[1], "play") || argc < 3) {
        fprintf(stderr, "usage: %s [new <name> | play <account id>]\n", argv[0]);
        return 2;
    }
    const char *me = argv[2];
    wz_accounts_touch(me);
    show("player settings", wz_accounts_settings(me, game()));

    /* Loading screen: fetch; remote newer than local → ask. */
    char *report = wz_sync_fetch(me, game(), server);
    if (!report) {
        printf("offline (%s): playing with the local copy\n", wz_last_error());
    } else {
        int prompt = strstr(report, "\"needs_prompt\":true") != NULL;
        wz_string_free(report);
        if (prompt) {
            int use = ask("Use the newer progress from another device?");
            wz_sync_resolve(me, game(), use ? "use_remote" : "keep_local", NULL);
        }
    }

    /* Play: one more level done. */
    char *level = wz_sync_get(me, game(), "level");
    int n = level ? atoi(level) : 0;
    if (level) wz_string_free(level);
    char value[32];
    snprintf(value, sizeof value, "%d", n + 1);
    wz_sync_set(me, game(), "level", value, 0);
    printf("level %d done\n", n + 1);

    /* Quit: upload if something changed and the player agrees. */
    if (wz_sync_has_local_changes(me, game()) == 1 && ask("Upload your progress?"))
        return show("upload", wz_sync_upload(me, game(), server));
    return 0;
}
