/* warpzone-kit from C: a glyph, the input mode, seats and the warp menu
 * bindings. Runs offline; exits non-zero when something is off.
 *   make kit && ./kit [out.ppm]   (writes the A button as a PPM image) */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "warpzone.h"

#define CHECK(c) do { if (!(c)) { fprintf(stderr, "failed: %s (%s)\n", #c, wz_last_error()); return 1; } } while (0)

int main(int argc, char **argv) {
    /* A glyph: the south button of a PlayStation pad (Cross), 32 px. */
    wz_glyph_style st = { WZ_PAD_PLAYSTATION, 0, 0, 0 };
    uint32_t w = wz_glyph_width("south", 32, &st);
    CHECK(w == 32);
    uint8_t *px = malloc((size_t)w * 32 * 4);
    CHECK(wz_glyph_render("south", 32, &st, px, (size_t)w * 32 * 4) == w);
    if (argc > 1) {
        FILE *f = fopen(argv[1], "wb");
        CHECK(f != NULL);
        fprintf(f, "P6 %u 32 255\n", w);
        for (uint32_t i = 0; i < w * 32; i++) {
            /* Over a dark background. */
            unsigned a = px[i * 4 + 3];
            for (int c = 0; c < 3; c++) fputc((px[i * 4 + c] * a + 24 * (255 - a)) / 255, f);
        }
        fclose(f);
    }
    free(px);
    CHECK(wz_glyph_width("no-such-glyph", 32, NULL) == 0);

    wz_glyph_atlas *atlas = wz_glyph_atlas_build("a,b,x,y,key:esc,dpad-up", 24, NULL);
    CHECK(atlas != NULL);
    uint32_t x, y, gw, gh, aw, ah;
    CHECK(wz_glyph_atlas_find(atlas, "key:esc", &x, &y, &gw, &gh) == 1);
    wz_glyph_atlas_size(atlas, &aw, &ah);
    CHECK(x + gw <= aw && y + gh <= ah && wz_glyph_atlas_pixels(atlas) != NULL);
    wz_glyph_atlas_free(atlas);

    /* Input mode: a pad shows pad glyphs until the keyboard is used. */
    wz_input_tracker *m = wz_input_tracker_new(0);
    wz_input_pad_connected(m, wz_pad_family_from_name("Xbox Wireless Controller"));
    CHECK(wz_input_hints(m) == 2);
    wz_input_key(m);
    CHECK(wz_input_hints(m) == 1);
    wz_input_tracker_free(m);

    /* Seats: a controller joins, is unplugged (pause), comes back. */
    wz_seats *s = wz_seats_new(0, NULL);
    CHECK(wz_seats_apply(s, "{\"add_seat\":{\"control\":\"idle\"}}") == 0);
    uint8_t slot = 0;
    char cmd[256], ev[256];
    CHECK(wz_seats_device_connected(s, "pad:030000005e0400008e02000014010000#0", &slot, cmd, sizeof cmd) == 1);
    snprintf(cmd, sizeof cmd, "{\"join\":{\"machine\":0,\"slot\":%u,\"account\":null,\"name\":\"Ada\",\"seat\":\"auto\"}}", slot);
    CHECK(wz_seats_apply(s, cmd) == 0);
    CHECK(wz_seats_seat_of(s, 0) == 0);
    CHECK(wz_seats_device_disconnected(s, "pad:030000005e0400008e02000014010000#0", cmd, sizeof cmd) == 1);
    CHECK(wz_seats_apply(s, cmd) == 0);
    CHECK(wz_seats_paused(s) == 1);
    CHECK(wz_seats_device_connected(s, "pad:030000005e0400008e02000014010000#1", &slot, cmd, sizeof cmd) == 2);
    CHECK(wz_seats_apply(s, cmd) == 0);
    CHECK(wz_seats_paused(s) == 0);
    int events = 0;
    while (wz_seats_next_event(s, ev, sizeof ev) > 0) events++;
    CHECK(events >= 5);
    wz_seats_free(s);

    char buf[2048];
    CHECK(wz_warp_menu_bindings_json(buf, sizeof buf) < sizeof buf);
    CHECK(strstr(buf, "\"switch_game\"") != NULL);
    CHECK(wz_volume_gain(0.5f) == 0.25f);
    printf("warpzone-kit from C: ok (%d seat events)\n", events);
    return 0;
}
