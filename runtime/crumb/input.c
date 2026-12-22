#include "crumb.h"
#include "crumb_internal.h"
#include "gfx_internal.h"

#include <string.h>

static unsigned char key_down_state[CRUMB_KEY_COUNT];
static unsigned char key_pressed_state[CRUMB_KEY_COUNT];
static unsigned char key_released_state[CRUMB_KEY_COUNT];
static int quit_requested = 0;
static uint16_t buttons, previous_buttons;
static float sticks[6];
static bool connected;

static int valid_key(int key) { return key >= 0 && key < CRUMB_KEY_COUNT; }

void crumb_input_reset(void) {
    memset(key_down_state, 0, sizeof(key_down_state));
    memset(key_pressed_state, 0, sizeof(key_pressed_state));
    memset(key_released_state, 0, sizeof(key_released_state));
    quit_requested = 0;
    previous_buttons = 0;
    crumb_input_pad(false, 0, NULL);
}

void crumb_input_begin_frame(void) {
    previous_buttons = buttons;
    memset(key_pressed_state, 0, sizeof(key_pressed_state));
    memset(key_released_state, 0, sizeof(key_released_state));
}

void crumb_input_set_key(int key, int is_down) {
    if (!valid_key(key)) {
        return;
    }
    if (is_down && !key_down_state[key]) {
        key_down_state[key] = 1;
        key_pressed_state[key] = 1;
    } else if (!is_down && key_down_state[key]) {
        key_down_state[key] = 0;
        key_released_state[key] = 1;
    }
}

void crumb_input_release_all(void) {
    int key;

    crumb_input_pad(false, 0, NULL);
    for (key = 0; key < CRUMB_KEY_COUNT; ++key) {
        crumb_input_set_key(key, 0);
    }
}

bool crumb_key_down(int key) { return valid_key(key) && key_down_state[key] != 0; }

bool crumb_key_pressed(int key) { return valid_key(key) && key_pressed_state[key] != 0; }

bool crumb_key_released(int key) { return valid_key(key) && key_released_state[key] != 0; }

void crumb_request_quit(void) { quit_requested = 1; }

int crumb_quit_requested(void) { return quit_requested; }

void crumb_input_pad(bool present, uint16_t held, const float axes[6]) {
    connected = present;
    buttons = held;
    if (axes)
        memcpy(sticks, axes, sizeof sticks);
    else
        memset(sticks, 0, sizeof sticks);
}

static bool button_in(int button, uint16_t bits) {
    return button >= 0 && button < 16 && (bits & (1u << button));
}

bool crumb_pad_connected(void) { return connected; }
bool crumb_pad_down(int button) { return button_in(button, buttons); }
bool crumb_pad_pressed(int button) { return button_in(button, buttons & ~previous_buttons); }
bool crumb_pad_released(int button) { return button_in(button, previous_buttons & ~buttons); }
float crumb_pad_axis(int axis) { return axis >= 0 && axis < 6 ? sticks[axis] : 0; }

#ifndef CRUMB_PADS
void crumb_rumble(float low, float high, float seconds) {
    (void)low;
    (void)high;
    (void)seconds;
}
#endif
