#include "crumb.h"
#ifdef CRUMB_GFX
#include "gfx_internal.h"
#endif

#include <stdint.h>

static unsigned char pixels[CRUMB_FRAMEBUFFER_BYTES];

static unsigned char clamp_color(int component) {
    if (component < 0) {
        return 0;
    }
    if (component > 255) {
        return 255;
    }
    return (unsigned char)component;
}

static void write_pixel(int x, int y, unsigned char red, unsigned char green, unsigned char blue) {
    const int offset = y * CRUMB_FRAMEBUFFER_STRIDE + x * CRUMB_FRAMEBUFFER_CHANNELS;
    pixels[offset] = red;
    pixels[offset + 1] = green;
    pixels[offset + 2] = blue;
}

void crumb_clear_rgb(int red, int green, int blue) {
#ifdef CRUMB_GFX
    crumb_fill_rect(0, 0, CRUMB_FRAMEBUFFER_WIDTH, CRUMB_FRAMEBUFFER_HEIGHT, red, green, blue);
    return;
#endif
    int x;
    int y;
    const unsigned char clamped_red = clamp_color(red);
    const unsigned char clamped_green = clamp_color(green);
    const unsigned char clamped_blue = clamp_color(blue);

    for (y = 0; y < CRUMB_FRAMEBUFFER_HEIGHT; ++y) {
        for (x = 0; x < CRUMB_FRAMEBUFFER_WIDTH; ++x) {
            write_pixel(x, y, clamped_red, clamped_green, clamped_blue);
        }
    }
}

typedef struct {
    int left, top, right, bottom;
} Bounds;

static Bounds clip(int x, int y, int width, int height) {
    const int64_t right = (int64_t)x + width;
    const int64_t bottom = (int64_t)y + height;
    if (width <= 0 || height <= 0 || right <= 0 || bottom <= 0 || x >= CRUMB_FRAMEBUFFER_WIDTH ||
        y >= CRUMB_FRAMEBUFFER_HEIGHT) {
        return (Bounds){0};
    }
    return (Bounds){x < 0 ? 0 : x, y < 0 ? 0 : y,
                    right > CRUMB_FRAMEBUFFER_WIDTH ? CRUMB_FRAMEBUFFER_WIDTH : (int)right,
                    bottom > CRUMB_FRAMEBUFFER_HEIGHT ? CRUMB_FRAMEBUFFER_HEIGHT : (int)bottom};
}

void crumb_fill_rect(int x, int y, int width, int height, int red, int green, int blue) {
    const Bounds bounds = clip(x, y, width, height);
    const unsigned char r = clamp_color(red), g = clamp_color(green), b = clamp_color(blue);
#ifdef CRUMB_GFX
    crumb_gfx_rect(bounds.left, bounds.top, bounds.right - bounds.left, bounds.bottom - bounds.top,
                   r, g, b, 255);
    return;
#endif
    for (int row = bounds.top; row < bounds.bottom; ++row) {
        for (int col = bounds.left; col < bounds.right; ++col) {
            write_pixel(col, row, r, g, b);
        }
    }
}

void crumb_blend_rect(int x, int y, int width, int height, int red, int green, int blue,
                      int alpha) {
    if (alpha <= 0) {
        return;
    }
    if (alpha >= 255) {
        crumb_fill_rect(x, y, width, height, red, green, blue);
        return;
    }
    const Bounds bounds = clip(x, y, width, height);
#ifdef CRUMB_GFX
    crumb_gfx_rect(bounds.left, bounds.top, bounds.right - bounds.left, bounds.bottom - bounds.top,
                   clamp_color(red), clamp_color(green), clamp_color(blue), alpha);
    return;
#endif
    const int channels[] = {clamp_color(red), clamp_color(green), clamp_color(blue)};
    for (int row = bounds.top; row < bounds.bottom; ++row) {
        unsigned char *pixel =
            pixels + row * CRUMB_FRAMEBUFFER_STRIDE + bounds.left * CRUMB_FRAMEBUFFER_CHANNELS;
        for (int col = bounds.left; col < bounds.right; ++col) {
            for (int c = 0; c < CRUMB_FRAMEBUFFER_CHANNELS; ++c) {
                pixel[c] =
                    (unsigned char)((channels[c] * alpha + pixel[c] * (255 - alpha) + 127) / 255);
            }
            pixel += CRUMB_FRAMEBUFFER_CHANNELS;
        }
    }
}

int crumb_read_rgb(int x, int y) {
    if (x < 0 || y < 0 || x >= CRUMB_FRAMEBUFFER_WIDTH || y >= CRUMB_FRAMEBUFFER_HEIGHT) {
        return 0;
    }
    const unsigned char *pixel =
        crumb_framebuffer_pixels() + y * CRUMB_FRAMEBUFFER_STRIDE + x * CRUMB_FRAMEBUFFER_CHANNELS;
    return (pixel[0] << 16) | (pixel[1] << 8) | pixel[2];
}

const unsigned char *crumb_framebuffer_pixels(void) {
#ifdef CRUMB_GFX
    crumb_gfx_read(pixels);
#endif
    return pixels;
}
