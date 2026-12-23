#ifndef CRUMB_GFX_INTERNAL_H
#define CRUMB_GFX_INTERNAL_H
#include "gfx.h"

#ifdef __OBJC__
#include "crumb.h"
#include <CoreGraphics/CoreGraphics.h>
#include <math.h>

/* Drawing and mouse input must agree even on odd-sized backing surfaces. */
enum crumb_scaling { CRUMB_PIXEL, CRUMB_SMOOTH, CRUMB_METAL_VIEWPORT };
static inline CGRect crumb_display_rect(CGSize size, enum crumb_scaling mode) {
    double scale = fmin(size.width / CRUMB_FRAMEBUFFER_WIDTH, size.height / CRUMB_FRAMEBUFFER_HEIGHT);
    if (mode == CRUMB_PIXEL && scale >= 1)
        scale = floor(scale);
    double width = CRUMB_FRAMEBUFFER_WIDTH * scale, height = CRUMB_FRAMEBUFFER_HEIGHT * scale;
    double x = (size.width - width) / 2, y = (size.height - height) / 2;
    if (mode != CRUMB_METAL_VIEWPORT) {
        x = floor(x);
        y = floor(y);
    }
    return CGRectMake(x, y, width, height);
}
#endif

enum { CRUMB_TEXTURES = 96, CRUMB_SOLID = -1 };
struct crumb_draw {
    int shader, target, blend;
    int left, top, right, bottom;
    const void *params;
};
int crumb_gfx_init(void);
void crumb_gfx_end_frame(void);
void crumb_gfx_shutdown(void);
void crumb_gfx_rect(int x, int y, int w, int h, int r, int g, int b, int a);
void crumb_gfx_read(unsigned char *rgb);
void crumb_capture(const struct crumb_shader_desc *shader, void *dest);

#ifdef CRUMB_METAL
extern bool crumb_gpu;
void crumb_cpu_fallback(struct crumb_draw job);
void crumb_metal_transfer(int image, void *bytes, bool upload);
int crumb_metal_init(void);
void crumb_metal_draw(struct crumb_draw draw);
void crumb_metal_read(unsigned char *rgb);
void crumb_metal_end_frame(void);
void crumb_metal_shutdown(void);
#ifdef __OBJC__
@class CAMetalLayer;
void crumb_metal_attach(CAMetalLayer *layer);
void crumb_metal_present(CAMetalLayer *layer);
#endif
#endif

void crumb_poll_pad(bool active);
void crumb_input_pad(bool connected, uint16_t buttons, const float axes[6]);
#endif
