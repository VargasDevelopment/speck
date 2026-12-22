#ifndef CRUMB_GFX_H
#define CRUMB_GFX_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

enum { CRUMB_SCREEN = -1 };
enum crumb_blend {
    CRUMB_BLEND_NONE = 0,
    CRUMB_BLEND_OVER = 1, /* premultiplied */
    CRUMB_BLEND_ADD = 2,
    CRUMB_BLEND_MULTIPLY = 3
};

/* Emitted by the compiler. Handles index spk_images directly. */
struct crumb_image_desc {
    int32_t width;
    int32_t height;
    const uint8_t *rgba; /* premultiplied RGBA8, top-down; NULL for a render target */
};

/* One captured global: copy size bytes from source to offset in the packed block. */
struct crumb_global_slice {
    const void *source;
    uint32_t size;
    uint32_t offset;
};

/* CPU entry: reads the same params and packed globals the Metal function reads. */
typedef void (*crumb_shader_fn)(const void *params, const void *globals, float x, float y,
                                float out[4]);

struct crumb_shader_desc {
    const char *metal_name; /* fragment function in spk_metal_source */
    crumb_shader_fn native;
    const struct crumb_global_slice *globals;
    uint32_t global_count;
    uint32_t globals_size;
    uint32_t params_size;
    /* 1 for a self-sample, 0 if safe, -1 for pixel-dependent handles. */
    int32_t (*feedback)(int32_t target, const void *params, const void *globals);
};

/* All five symbols exist in every program. Counts are zero without images or shaders. */
extern const struct crumb_image_desc spk_images[];
extern const int32_t spk_image_count;
extern const struct crumb_shader_desc spk_shaders[];
extern const int32_t spk_shader_count;
extern const char spk_metal_source[];

/*
 * Metal binding contract. The runtime supplies the vertex stage and calls
 *   fragment float4 NAME(float4 p [[position]],
 *                        constant PARAMS &params [[buffer(0)]],
 *                        constant GLOBALS &globals [[buffer(1)]],
 *                        array<texture2d<float>, 96> images [[texture(0)]])
 * Unused slots and SCREEN sample as transparent black. Samplers are declared in the source.
 */

void crumb_shade(int32_t shader, int32_t target, float x, float y, float width, float height,
                 int32_t blend, const void *params);

/* Called by native shader functions. */
void crumb_sample(int32_t image, float u, float v, float out[4]);
void crumb_sample_repeat(int32_t image, float u, float v, float out[4]);
void crumb_texel(int32_t image, int32_t x, int32_t y, float out[4]);
void crumb_image_size(int32_t image, float out[2]);

bool crumb_pad_down(int32_t button);
bool crumb_pad_pressed(int32_t button);
bool crumb_pad_released(int32_t button);
float crumb_pad_axis(int32_t axis);
bool crumb_pad_connected(void);
void crumb_rumble(float low, float high, float seconds);

#ifdef __cplusplus
}
#endif

#endif
