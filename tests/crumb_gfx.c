#define _POSIX_C_SOURCE 200809L
#include "crumb.h"
#include "gfx_internal.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static const uint8_t rgba[] = {255, 0, 0, 255, 0, 0, 255, 255};
const struct crumb_image_desc spk_images[] = {
    {2, 1, rgba}, {CRUMB_FRAMEBUFFER_WIDTH, CRUMB_FRAMEBUFFER_HEIGHT, NULL}};
const int32_t spk_image_count = 2;
static float tint[4] = {1, 1, 1, 1};
static const struct crumb_global_slice slice = {tint, sizeof tint, 0};

static void shader(const void *params, const void *globals, float x, float y, float out[4]) {
    int i = *(const int *)params;
    if (i == -2)
        crumb_sample_repeat(0, 0, .5f, out);
    else if (i == -3)
        crumb_texel(0, -1, 0, out);
    else if (i == -4)
        crumb_sample(0, .5f, .5f, out);
    else if (i == -5)
        crumb_sample(0, -1, .5f, out);
    else if (i < 0)
        for (int c = 0; c < 4; c++)
            out[c] = 1;
    else
        crumb_sample(i, x / CRUMB_FRAMEBUFFER_WIDTH, y / CRUMB_FRAMEBUFFER_HEIGHT, out);
    for (int c = 0; c < 4; c++)
        out[c] *= ((const float *)globals)[c];
}
static int32_t guard(int target, const void *params, const void *globals) {
    (void)globals;
    return *(const int *)params == target ? -1 : 0;
}

const struct crumb_shader_desc spk_shaders[] = {{"paint", shader, &slice, 1, 16, 4, guard}};
const int32_t spk_shader_count = 1;
#define STR1(n) #n
#define STR(n) STR1(n)
const char spk_metal_source[] =
    "#include <metal_stdlib>\nusing namespace metal;\n"
    "fragment float4 paint(float4 p [[position]],constant int &i [[buffer(0)]],"
    "constant float4 &g [[buffer(1)]],array<texture2d<float>,96> t [[texture(0)]]){"
    "constexpr sampler s(filter::linear,address::clamp_to_edge);"
    "constexpr sampler r(filter::linear,address::repeat);"
    "if(i==-2) return g*t[0].sample(r,float2(0,.5));"
    "if(i==-3) return float4(0);"
    "if(i==-4) return g*t[0].sample(s,float2(.5));"
    "if(i==-5) return g*t[0].sample(s,float2(-1,.5));"
    "if(i<0) return g;"
    "return g*t[i].sample(s,p.xy/float2(" STR(CRUMB_FRAMEBUFFER_WIDTH) "," STR(
        CRUMB_FRAMEBUFFER_HEIGHT) "));}";

static void check(int x, int y, int expected) {
    int actual = crumb_read_rgb(x, y);
    for (int c = 0; c < 24; c += 8) {
        if (abs(((actual >> c) & 255) - ((expected >> c) & 255)) > 1) {
            fprintf(stderr, "(%d,%d): %06x expected %06x\n", x, y, actual, expected);
            abort();
        }
    }
}

static void test(void) {
    int i = -1;
    crumb_clear_rgb(0, 0, 0);
    tint[0] = .25f;
    crumb_shade(0, 1, -1, -1, 4, 4, 0, &i);
    tint[0] = .5f;
    crumb_shade(0, 1, 1, 0, 1, 1, 0, &i);
    tint[0] = 1;
    crumb_gfx_end_frame();
    i = 1;
    crumb_shade(0, 1, 0, 0, 3, 3, 2, &i);
    crumb_shade(0, -1, 0, 0, 64, 64, 0, &i);
    i = -2;
    crumb_shade(0, -1, 0, 1, 1, 1, 0, &i);
    i = -3;
    crumb_shade(0, -1, 1, 1, 1, 1, 0, &i);
    i = -4;
    crumb_shade(0, -1, 2, 1, 1, 1, 0, &i);
    i = -5;
    crumb_shade(0, -1, 3, 1, 1, 1, 0, &i);
    check(0, 0, 0x40ffff);
    check(1, 0, 0x80ffff);
    check(3, 0, 0);
    check(0, 1, 0x800080);
    check(1, 1, 0);
    check(2, 1, 0x800080);
    check(3, 1, 0xff0000);
    crumb_fill_rect(-1, 0, 2, 1, 128, 64, 32);
    i = -1;
    tint[0] = tint[1] = tint[2] = tint[3] = .5f;
    crumb_shade(0, -1, 0, 0, 1, 1, 3, &i);
    check(0, 0, 0x402010);
    crumb_shade(0, -1, 0, 0, 1, 1, 2, &i);
    check(0, 0, 0xc0a090);
    crumb_shade(0, -1, 0, 0, 1, 1, 1, &i);
    check(0, 0, 0xe0d0c8);
    crumb_blend_rect(0, 0, 1, 1, 0, 0, 0, 128);
    check(0, 0, 0x706864);
}

static void benchmark(void) {
    const int w = CRUMB_FRAMEBUFFER_WIDTH, h = CRUMB_FRAMEBUFFER_HEIGHT;
    int count = 12;
#ifdef CRUMB_METAL
    if (crumb_gpu)
        count = 180;
#endif
    struct timespec cpu_start, cpu_end;
    clock_gettime(CLOCK_THREAD_CPUTIME_ID, &cpu_start);
    struct timespec start, end;
    clock_gettime(CLOCK_MONOTONIC, &start);
    for (int f = 0; f < count; f++) {
        int image = 0;
        for (int i = 0; i < 400; i++) {
            tint[0] = i / 400.f;
            crumb_shade(0, 1, (i * 37 + f) % w, (i * 91) % h, 128, 128, 1, &image);
        }
        image = 1;
        crumb_shade(0, -1, 0, 0, w, h, 0, &image);
        crumb_gfx_end_frame();
    }
    clock_gettime(CLOCK_MONOTONIC, &end);
    clock_gettime(CLOCK_THREAD_CPUTIME_ID, &cpu_end);
    printf("Main thread CPU time %.3f ms/frame\n", ((cpu_end.tv_sec - cpu_start.tv_sec) * 1000 +
                                                    (cpu_end.tv_nsec - cpu_start.tv_nsec) * 1e-6) /
                                                       count);
    printf("Submit wall time %.3f ms/frame\n",
           ((end.tv_sec - start.tv_sec) * 1000 + (end.tv_nsec - start.tv_nsec) * 1e-6) / count);
}

int main(int argc, char **argv) {
    (void)argv;
    assert(!crumb_gfx_init());
    if (argc == 1)
        test();
    else
        benchmark();
    crumb_gfx_shutdown();
    return 0;
}
