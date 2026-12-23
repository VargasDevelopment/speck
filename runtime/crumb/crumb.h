#ifndef CRUMB_H
#define CRUMB_H

#include <stdbool.h>
#include "storage.h"

#ifdef __cplusplus
extern "C" {
#endif

#define CRUMB_ABI_VERSION 1
#ifndef CRUMB_FRAMEBUFFER_WIDTH
#define CRUMB_FRAMEBUFFER_WIDTH 320
#endif
#ifndef CRUMB_FRAMEBUFFER_HEIGHT
#define CRUMB_FRAMEBUFFER_HEIGHT 180
#endif
#define CRUMB_FRAMEBUFFER_CHANNELS 3
#define CRUMB_FRAMEBUFFER_STRIDE (CRUMB_FRAMEBUFFER_WIDTH * CRUMB_FRAMEBUFFER_CHANNELS)
#define CRUMB_FRAMEBUFFER_BYTES (CRUMB_FRAMEBUFFER_STRIDE * CRUMB_FRAMEBUFFER_HEIGHT)

/* Speck entry points supplied by the generated game object. */
void spk_start(void);
void spk_update(float dt);
void spk_draw(void);

/* CRuMB v1 portable runtime API. */
int crumb_init(void);
float crumb_frame_delta(void);
float crumb_sin(float angle);
float crumb_sqrt(float value);
void crumb_tone(float frequency, float seconds, float volume);
void crumb_noise(float seconds, float volume);
void crumb_sound_play(int sound, float volume);
void crumb_sound_pause(void);
void crumb_sound_resume(void);
void crumb_sound_stop(void);
float crumb_sound_position(void);
void crumb_sound_seek(float seconds);
void crumb_print_i32(int value);
void crumb_debug_frame(int frame, float value);
void crumb_source_location(const char *path, int line, int column);
void crumb_bounds_fail(int index, int length);
void crumb_division_fail(int dividend, int divisor);
void crumb_remainder_fail(int dividend, int divisor);
void crumb_clear_rgb(int red, int green, int blue);
void crumb_fill_rect(int x, int y, int width, int height, int red, int green, int blue);
int crumb_read_rgb(int x, int y);
void crumb_blend_rect(int x, int y, int width, int height, int red, int green, int blue, int alpha);
bool crumb_key_down(int key);
bool crumb_key_pressed(int key);
bool crumb_key_released(int key);
float crumb_mouse_x(void);
float crumb_mouse_y(void);
bool crumb_mouse_down(int button);
bool crumb_mouse_pressed(int button);
void crumb_show_cursor(bool visible);
void crumb_request_quit(void);
const unsigned char *crumb_framebuffer_pixels(void);
void crumb_shutdown(void);
int crumb_run(void);

#ifdef __cplusplus
}
#endif

#endif
