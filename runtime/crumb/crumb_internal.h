#ifndef CRUMB_INTERNAL_H
#define CRUMB_INTERNAL_H

#include <stdbool.h>

/* UTF-8 game title emitted by the compiler for presenters. */
extern const char spk_game_title[];

enum crumb_present_result {
    CRUMB_PRESENT_ERROR = -1,
    CRUMB_PRESENT_CONTINUE = 0,
    CRUMB_PRESENT_STOP = 1
};

enum crumb_key {
#define SPECK_KEY(suffix, variant, id, browser, macos, modifier) CRUMB_KEY_##suffix = id,
#include "keys.def"
#undef SPECK_KEY
    CRUMB_KEY_COUNT
};

void crumb_audio_init(void);
void crumb_audio_shutdown(void);

int crumb_present_init(void);
int crumb_present_poll(void);
int crumb_present(void);
void crumb_present_shutdown(void);

void crumb_input_reset(void);
void crumb_input_begin_frame(void);
void crumb_input_set_key(int key, int is_down);
enum { CRUMB_MOUSE_BUTTONS = 3 };
void crumb_input_set_pointer(float x, float y);
void crumb_input_set_mouse(int button, bool down);
bool crumb_cursor_visible(bool fullscreen);
void crumb_input_release_all(void);
int crumb_quit_requested(void);

int crumb_platform_init(void);
int crumb_platform_should_stop(void);
void crumb_platform_shutdown(void);

#endif
