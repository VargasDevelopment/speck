#include "crumb.h"
#include "gfx_internal.h"

#include <math.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#ifdef CRUMB_METAL
bool crumb_gpu;
#endif

void crumb_image_size(int image, float out[2]) {
    if (image == CRUMB_SCREEN) {
        out[0] = CRUMB_FRAMEBUFFER_WIDTH;
        out[1] = CRUMB_FRAMEBUFFER_HEIGHT;
    } else if (image >= 0 && image < spk_image_count) {
        out[0] = spk_images[image].width;
        out[1] = spk_images[image].height;
    } else {
        out[0] = out[1] = 0;
    }
}

#ifdef CRUMB_GFX
typedef struct {
    _Float16 c[4];
} Pixel;
static Pixel *targets[CRUMB_TEXTURES], *scratch;
static uint8_t screen[CRUMB_FRAMEBUFFER_WIDTH * CRUMB_FRAMEBUFFER_HEIGHT][4];
static void *globals;
static struct crumb_draw draw;
static atomic_bool feedback;
static bool screen_dirty;

static bool readable(int image) {
    if (image < 0 || image >= spk_image_count)
        return false;
    if (image != draw.target)
        return true;
    atomic_store(&feedback, true);
    return false;
}

static void fetch(int image, int x, int y, float out[4]) {
    const struct crumb_image_desc *desc = &spk_images[image];
    size_t i = y * desc->width + x;
    for (int c = 0; c < 4; c++)
        out[c] = desc->rgba ? desc->rgba[i * 4 + c] / 255.f : targets[image][i].c[c];
}

void crumb_texel(int image, int x, int y, float out[4]) {
    if (readable(image) && x >= 0 && y >= 0 && x < spk_images[image].width &&
        y < spk_images[image].height)
        fetch(image, x, y, out);
    else
        memset(out, 0, 4 * sizeof(float));
}

static float coord(float u, int size, bool repeat) {
    if (!isfinite(u))
        return 0;
    return (repeat ? u - floorf(u) : fminf(1, fmaxf(0, u))) * size - .5f;
}

static int index_at(int i, int size, bool repeat) {
    if (i < 0)
        return repeat ? size - 1 : 0;
    if (i >= size)
        return repeat ? 0 : size - 1;
    return i;
}

static void bilinear(int image, float u, float v, float out[4], bool repeat) {
    if (!readable(image)) {
        memset(out, 0, 4 * sizeof(float));
        return;
    }
    int w = spk_images[image].width, h = spk_images[image].height;
    float x = coord(u, w, repeat), y = coord(v, h, repeat);
    int i = floorf(x), j = floorf(y);
    float fx = x - i, fy = y - j;
    int l = index_at(i, w, repeat), r = index_at(i + 1, w, repeat);
    int t = index_at(j, h, repeat), b = index_at(j + 1, h, repeat);
    float tl[4], tr[4], bl[4], br[4];
    fetch(image, l, t, tl);
    fetch(image, r, t, tr);
    fetch(image, l, b, bl);
    fetch(image, r, b, br);
    for (int c = 0; c < 4; c++)
        out[c] = (1 - fy) * ((1 - fx) * tl[c] + fx * tr[c]) + fy * ((1 - fx) * bl[c] + fx * br[c]);
}

void crumb_sample(int image, float u, float v, float out[4]) { bilinear(image, u, v, out, false); }
void crumb_sample_repeat(int image, float u, float v, float out[4]) {
    bilinear(image, u, v, out, true);
}

static float blend(float src, float dst, float a) {
    switch (draw.blend) {
    case CRUMB_BLEND_ADD:
        return src + dst;
    case CRUMB_BLEND_MULTIPLY:
        return src * dst;
    case CRUMB_BLEND_OVER:
        return src + dst * (1 - a);
    default:
        return src;
    }
}

static void raster(int y) {
    bool display = draw.target == CRUMB_SCREEN;
    int stride = display ? CRUMB_FRAMEBUFFER_WIDTH : spk_images[draw.target].width;
    crumb_shader_fn shader = draw.shader == CRUMB_SOLID ? NULL : spk_shaders[draw.shader].native;
    for (int x = draw.left; x < draw.right; x++) {
        float color[4];
        if (shader)
            shader(draw.params, globals, x + .5f, y + .5f, color);
        else
            memcpy(color, draw.params, sizeof color);
        int i = y * stride + x;
        if (display) {
            for (int c = 0; c < 4; c++) {
                float value = blend(color[c], screen[i][c] / 255.f, color[3]);
                screen[i][c] = (uint8_t)(fminf(1, fmaxf(0, value)) * 255 + .5f);
            }
        } else {
            for (int c = 0; c < 4; c++)
                scratch[i].c[c] = blend(color[c], targets[draw.target][i].c[c], color[3]);
        }
    }
}

enum { MAX_WORKERS = 7 };
static pthread_t workers[MAX_WORKERS];
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t start = PTHREAD_COND_INITIALIZER, done = PTHREAD_COND_INITIALIZER;
static atomic_int row;
static unsigned generation, pending, worker_count;
static bool stopping;

static void rows(void) {
    for (;;) {
        int y = atomic_fetch_add_explicit(&row, 1, memory_order_relaxed);
        if (y >= draw.bottom)
            return;
        raster(y);
    }
}

static void *worker(void *unused) {
    (void)unused;
    unsigned seen = 0;
    pthread_mutex_lock(&lock);
    for (;;) {
        while (!stopping && seen == generation)
            pthread_cond_wait(&start, &lock);
        if (stopping)
            break;
        seen = generation;
        pthread_mutex_unlock(&lock);
        rows();
        pthread_mutex_lock(&lock);
        if (!--pending)
            pthread_cond_signal(&done);
    }
    pthread_mutex_unlock(&lock);
    return NULL;
}

void crumb_capture(const struct crumb_shader_desc *shader, void *dest) {
    for (uint32_t i = 0; i < shader->global_count; i++) {
        const struct crumb_global_slice *s = shader->globals + i;
        memcpy((uint8_t *)dest + s->offset, s->source, s->size);
    }
}

static void cpu_draw(struct crumb_draw job);

static void submit(struct crumb_draw job) {
    if (job.left >= job.right || job.top >= job.bottom)
        return;
    if (job.target == CRUMB_SCREEN)
        screen_dirty = true;
#ifdef CRUMB_METAL
    if (crumb_gpu) {
        crumb_metal_draw(job);
        return;
    }
#endif
    cpu_draw(job);
}

static void cpu_draw(struct crumb_draw job) {
    draw = job;
    if (job.shader != CRUMB_SOLID)
        crumb_capture(spk_shaders + job.shader, globals);
    atomic_store(&feedback, false);
    if ((job.right - job.left) * (job.bottom - job.top) < 2048 || !worker_count) {
        for (int y = job.top; y < job.bottom; y++)
            raster(y);
    } else {
        pthread_mutex_lock(&lock);
        atomic_store(&row, job.top);
        pending = worker_count;
        generation++;
        pthread_cond_broadcast(&start);
        pthread_mutex_unlock(&lock);
        rows();
        pthread_mutex_lock(&lock);
        while (pending)
            pthread_cond_wait(&done, &lock);
        pthread_mutex_unlock(&lock);
    }
    // A dynamic self-sample anywhere invalidates the entire draw.
    if (atomic_load(&feedback)) {
        fprintf(stderr, "CRuMB shader %d samples its own target %d, skipping draw\n", job.shader,
                job.target);
    } else if (job.target != CRUMB_SCREEN) {
        for (int y = job.top; y < job.bottom; y++) {
            int i = y * spk_images[job.target].width + job.left;
            memcpy(targets[job.target] + i, scratch + i, (job.right - job.left) * sizeof(Pixel));
        }
    }
}

static int edge(float x, float size) { return (int)fminf(size, fmaxf(0, ceilf(x - .5f))); }

void crumb_shade(int shader, int target, float x, float y, float width, float height, int mode,
                 const void *params) {
    if (shader < 0 || shader >= spk_shader_count || mode < 0 || mode > 3 || target < -1 ||
        target >= spk_image_count || (target >= 0 && spk_images[target].rgba))
        return;
    float size[2];
    crumb_image_size(target, size);
    submit((struct crumb_draw){shader, target, mode, edge(x, size[0]), edge(y, size[1]),
                               edge(x + width, size[0]), edge(y + height, size[1]), params});
}

void crumb_gfx_rect(int x, int y, int w, int h, int r, int g, int b, int a) {
    float alpha = a / 255.f;
    float color[] = {r / 255.f * alpha, g / 255.f * alpha, b / 255.f * alpha, alpha};
    submit((struct crumb_draw){CRUMB_SOLID, CRUMB_SCREEN,
                               a == 255 ? CRUMB_BLEND_NONE : CRUMB_BLEND_OVER, x, y, x + w, y + h,
                               color});
}

void crumb_gfx_read(unsigned char *rgb) {
    // All consumers share framebuffer.c's RGB snapshot until the next screen draw.
    if (!screen_dirty)
        return;
    screen_dirty = false;
#ifdef CRUMB_METAL
    if (crumb_gpu) {
        crumb_metal_read(rgb);
        return;
    }
#endif
    for (int i = 0; i < CRUMB_FRAMEBUFFER_WIDTH * CRUMB_FRAMEBUFFER_HEIGHT; i++)
        memcpy(rgb + i * 3, screen[i], 3);
}

static int cpu_init(void);

int crumb_gfx_init(void) {
    if (spk_image_count > CRUMB_TEXTURES)
        return 1;
#ifdef CRUMB_METAL
    const char *gpu = getenv("SPECK_GPU");
    crumb_gpu = !gpu || strcmp(gpu, "0");
    if (crumb_gpu)
        return crumb_metal_init();
#endif
    return cpu_init();
}

static int cpu_init(void) {
    size_t largest = 1, capture_size = 16;
    for (int i = 0; i < spk_image_count; i++) {
        if (spk_images[i].rgba)
            continue;
        size_t n = (size_t)spk_images[i].width * spk_images[i].height;
        if (n > largest)
            largest = n;
        targets[i] = calloc(n, sizeof(Pixel));
        if (!targets[i])
            goto fail;
    }
    for (int i = 0; i < spk_shader_count; i++)
        if (spk_shaders[i].globals_size > capture_size)
            capture_size = spk_shaders[i].globals_size;
    scratch = calloc(largest, sizeof(Pixel));
    globals = calloc(1, capture_size);
    if (!scratch || !globals)
        goto fail;
    stopping = false;
    generation = 0;
    long cores = sysconf(_SC_NPROCESSORS_ONLN);
    while (worker_count < MAX_WORKERS && worker_count + 1 < cores &&
           !pthread_create(&workers[worker_count], NULL, worker, NULL))
        worker_count++;
    return 0;
fail:
    crumb_gfx_shutdown();
    return 1;
}

#ifdef CRUMB_METAL
// Pixel-dependent handles require executing the shader before deciding whether
// its writes are valid. Only synchronize textures for these exceptional draws.
void crumb_cpu_fallback(struct crumb_draw job) {
    if (!scratch && cpu_init())
        abort();
    for (int i = 0; i < spk_image_count; i++)
        if (targets[i])
            crumb_metal_transfer(i, targets[i], false);
    cpu_draw(job);
    if (!atomic_load(&feedback))
        crumb_metal_transfer(job.target, targets[job.target], true);
}
#endif

void crumb_gfx_end_frame(void) {
#ifdef CRUMB_METAL
    if (crumb_gpu)
        crumb_metal_end_frame();
#endif
}

void crumb_gfx_shutdown(void) {
#ifdef CRUMB_METAL
    if (crumb_gpu) {
        crumb_metal_shutdown();
    }
#endif
    pthread_mutex_lock(&lock);
    stopping = true;
    pthread_cond_broadcast(&start);
    pthread_mutex_unlock(&lock);
    while (worker_count)
        pthread_join(workers[--worker_count], NULL);
    free(scratch);
    free(globals);
    scratch = NULL;
    globals = NULL;
    for (int i = 0; i < spk_image_count; i++) {
        free(targets[i]);
        targets[i] = NULL;
    }
}
#endif
