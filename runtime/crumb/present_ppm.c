#include "crumb.h"
#include "crumb_internal.h"

#include <stdio.h>

#define CRUMB_STRINGIFY_INNER(value) #value
#define CRUMB_STRINGIFY(value) CRUMB_STRINGIFY_INNER(value)

#ifdef CRUMB_REPLAY
#include <stdint.h>

/* The host compiler writes a native u32 frame total followed by runs of
   (u32 duration, one byte per catalog key). No pacing or input parser here. */
static uint32_t frames_left;
static uint32_t held;

int crumb_present_init(void) {
    held = 0;
    if (fread(&frames_left, sizeof(frames_left), 1, stdin) != 1 || frames_left == 0) {
        return CRUMB_PRESENT_ERROR;
    }
    return CRUMB_PRESENT_CONTINUE;
}

int crumb_present_poll(void) {
    if (!held) {
        unsigned char keys[CRUMB_KEY_COUNT];
        if (fread(&held, sizeof(held), 1, stdin) != 1 || !held || held > frames_left ||
            fread(keys, sizeof(keys), 1, stdin) != 1) {
            return CRUMB_PRESENT_ERROR;
        }
        for (int key = 0; key < CRUMB_KEY_COUNT; ++key) {
            crumb_input_set_key(key, keys[key]);
        }
    }
    --held;
    --frames_left;
    return CRUMB_PRESENT_CONTINUE;
}
#else
int crumb_present_init(void) { return CRUMB_PRESENT_CONTINUE; }

int crumb_present_poll(void) { return CRUMB_PRESENT_CONTINUE; }

#endif

int crumb_present(void) {
    int done = CRUMB_PRESENT_CONTINUE;
#ifdef CRUMB_REPLAY
    if (frames_left && !crumb_quit_requested()) {
        return CRUMB_PRESENT_CONTINUE;
    }
    done = CRUMB_PRESENT_STOP;
#endif
    static const char header[] = "P6\n" CRUMB_STRINGIFY(
        CRUMB_FRAMEBUFFER_WIDTH) " " CRUMB_STRINGIFY(CRUMB_FRAMEBUFFER_HEIGHT) "\n255\n";
    FILE *output = fopen("build/frame.ppm", "wb");
    int failed = 0;

    if (output == NULL) {
        return CRUMB_PRESENT_ERROR;
    }
    if (fwrite(header, 1, sizeof(header) - 1, output) != sizeof(header) - 1) {
        failed = 1;
    }
    if (!failed && fwrite(crumb_framebuffer_pixels(), 1, CRUMB_FRAMEBUFFER_BYTES, output) !=
                       CRUMB_FRAMEBUFFER_BYTES) {
        failed = 1;
    }
    if (fclose(output) != 0) {
        failed = 1;
    }
    return failed ? CRUMB_PRESENT_ERROR : done;
}

void crumb_present_shutdown(void) {}

#undef CRUMB_STRINGIFY
#undef CRUMB_STRINGIFY_INNER
