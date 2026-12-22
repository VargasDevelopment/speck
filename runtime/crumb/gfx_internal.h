#ifndef CRUMB_GFX_INTERNAL_H
#define CRUMB_GFX_INTERNAL_H
#include "gfx.h"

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
