#include "crumb.h"
#include "crumb_internal.h"

#include <stdio.h>

#define CRUMB_STRINGIFY_INNER(value) #value
#define CRUMB_STRINGIFY(value) CRUMB_STRINGIFY_INNER(value)

#ifdef CRUMB_REPLAY
#include "audio_internal.h"
#include "gfx_internal.h"

#include <errno.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

enum { CRUMB_CAPTURE_SAMPLES = CRUMB_AUDIO_SAMPLE_RATE / 60 };

/* Native-endian private stream from cli/replay.rs. The header seeds storage
   before spk_start. Each run carries a complete input snapshot. */
extern const uint64_t spk_game_title_len;
static uint32_t frame;
static uint8_t pad, shot;
static uint32_t frames_left;
static uint32_t held;
/* Opt-in streams of every frame: packed RGB8 and one frame of interleaved s16le PCM. */
static FILE *video_capture;
static FILE *audio_capture;

static int close_captures(void) {
    int failed = 0;
    if (video_capture != NULL) {
        failed |= fclose(video_capture) != 0;
        video_capture = NULL;
    }
    if (audio_capture != NULL) {
        failed |= fclose(audio_capture) != 0;
        audio_capture = NULL;
    }
    return failed;
}

/* Paths may be FIFOs, so opening blocks until a reader such as ffmpeg opens them. */
static int open_capture(const char *variable, FILE **capture) {
    const char *path = getenv(variable);
    if (path == NULL) {
        return 0;
    }
    *capture = fopen(path, "wb");
    if (*capture == NULL) {
        fprintf(stderr, "CRuMB could not open capture %s: %s\n", path, strerror(errno));
        return 1;
    }
    return 0;
}

static int capture_frame(void) {
    if (shot) {
        uint32_t size[2] = {CRUMB_FRAMEBUFFER_WIDTH, CRUMB_FRAMEBUFFER_HEIGHT};
        char name[48];
        snprintf(name, sizeof name, "build/%u.rgb", frame);
        FILE *file = fopen(name, "wb");
        if (!file)
            return 1;
        int failed = fwrite(size, sizeof size, 1, file) != 1 ||
                     fwrite(crumb_framebuffer_pixels(), CRUMB_FRAMEBUFFER_BYTES, 1, file) != 1;
        if (fclose(file) || failed)
            return 1;
        shot = 0;
    }
    frame++;
    if (video_capture != NULL && fwrite(crumb_framebuffer_pixels(), 1, CRUMB_FRAMEBUFFER_BYTES,
                                        video_capture) != CRUMB_FRAMEBUFFER_BYTES) {
        return 1;
    }
    if (audio_capture != NULL) {
        int16_t samples[2 * CRUMB_CAPTURE_SAMPLES];
        const int count = CRUMB_CAPTURE_SAMPLES * crumb_audio_channels();
        unsigned char bytes[sizeof samples];
        crumb_audio_render(samples, CRUMB_CAPTURE_SAMPLES);
        for (int i = 0; i < count; ++i) {
            const uint16_t sample = (uint16_t)samples[i];
            bytes[2 * i] = (unsigned char)sample;
            bytes[2 * i + 1] = (unsigned char)(sample >> 8);
        }
        if (fwrite(bytes, 2, count, audio_capture) != (size_t)count) {
            return 1;
        }
    }
    return 0;
}

int crumb_present_init(void) {
    held = frame = shot = 0;
    if (fread(&frames_left, sizeof(frames_left), 1, stdin) != 1 || frames_left == 0 ||
        fread(&pad, 1, 1, stdin) != 1)
        return CRUMB_PRESENT_ERROR;
    crumb_storage_init(spk_game_title, spk_game_title_len);
    for (int slot = 0; slot < CRUMB_STORAGE_SLOT_COUNT; slot++) {
        uint8_t present;
        int32_t value;
        if (fread(&present, 1, 1, stdin) != 1 ||
            (present &&
             (fread(&value, sizeof value, 1, stdin) != 1 || !crumb_save_i32(slot, value))))
            return CRUMB_PRESENT_ERROR;
    }
    crumb_input_pad(pad, 0, NULL);
    if (open_capture("SPECK_CAPTURE_VIDEO", &video_capture) != 0 ||
        open_capture("SPECK_CAPTURE_AUDIO", &audio_capture) != 0) {
        (void)close_captures();
        return CRUMB_PRESENT_ERROR;
    }
    return CRUMB_PRESENT_CONTINUE;
}

/* Replay renders the shared mixer synchronously, one video frame at a time.
   Without audio capture it stays disabled, matching silent PPM builds. */
void crumb_audio_init(void) {
    crumb_audio_reset();
    crumb_audio_enable(audio_capture != NULL);
}

void crumb_audio_shutdown(void) { crumb_audio_reset(); }

int crumb_present_poll(void) {
    if (!held) {
        unsigned char keys[CRUMB_KEY_COUNT];
        uint16_t buttons;
        float axes[6], pointer[2];
        uint8_t mouse;
        if (fread(&held, sizeof(held), 1, stdin) != 1 || !held || held > frames_left ||
            fread(keys, sizeof(keys), 1, stdin) != 1 ||
            fread(&buttons, sizeof buttons, 1, stdin) != 1 ||
            fread(axes, sizeof axes, 1, stdin) != 1 ||
            fread(pointer, sizeof pointer, 1, stdin) != 1 ||
            fread(&mouse, 1, 1, stdin) != 1 || fread(&shot, 1, 1, stdin) != 1) {
            return CRUMB_PRESENT_ERROR;
        }
        crumb_input_pad(pad, buttons, axes);
        crumb_input_set_pointer(pointer[0], pointer[1]);
        for (int button = 0; button < CRUMB_MOUSE_BUTTONS; ++button)
            crumb_input_set_mouse(button, mouse & (1u << button));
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
    if (capture_frame() != 0) {
        fputs("CRuMB could not write replay capture\n", stderr);
        return CRUMB_PRESENT_ERROR;
    }
    if (frames_left && !crumb_quit_requested()) {
        return CRUMB_PRESENT_CONTINUE;
    }
    if (close_captures() != 0) {
        fputs("CRuMB could not finish replay capture\n", stderr);
        return CRUMB_PRESENT_ERROR;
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

void crumb_present_shutdown(void) {
#ifdef CRUMB_REPLAY
    (void)close_captures();
#endif
}

#undef CRUMB_STRINGIFY
#undef CRUMB_STRINGIFY_INNER
