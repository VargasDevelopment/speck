#include "crumb.h"
#include "gfx_internal.h"

#import <Metal/Metal.h>
#import <QuartzCore/CAMetalLayer.h>

enum { SLOTS = 3, ARENA_BYTES = 1024 * 1024 };
static id<MTLDevice> device;
static id<MTLCommandQueue> queue;
static id<MTLCommandBuffer> commands, submitted[SLOTS], latest;
static id<MTLRenderCommandEncoder> encoder;
static id<MTLTexture> screen, images[CRUMB_TEXTURES], black;
static NSArray<id<MTLRenderPipelineState>> *pipelines;
static id<MTLRenderPipelineState> displayPipeline;
static id<MTLBuffer> arena[SLOTS];
static NSUInteger used, slot, *captures;
static int target;
static bool profile;
static uint8_t pixels[CRUMB_FRAMEBUFFER_WIDTH * CRUMB_FRAMEBUFFER_HEIGHT][4];

static NSString *const stages =
    @"\n#include <metal_stdlib>\nusing namespace metal;\n"
     "struct CrumbVertex { float4 pos [[position]]; float2 uv; };\n"
     "vertex CrumbVertex crumbQuad(uint i [[vertex_id]]) {"
     " float2 uv = float2(i & 1, i >> 1);"
     " return { float4(uv * float2(2,-2) + float2(-1,1),0,1), uv }; }\n"
     "fragment float4 crumbSolid(constant float4 &c [[buffer(0)]]) { return c; }\n"
     "fragment float4 crumbDisplay(CrumbVertex v [[stage_in]], texture2d<float> tex "
     "[[texture(0)]]) {"
     " constexpr sampler s(filter::linear, address::clamp_to_edge);"
     " return float4(tex.sample(s,v.uv).rgb, 1); }\n";

static id<MTLRenderPipelineState> pipeline(id<MTLFunction> vertex, id<MTLFunction> fragment,
                                           MTLPixelFormat format, int blend) {
    MTLRenderPipelineDescriptor *desc = [MTLRenderPipelineDescriptor new];
    desc.vertexFunction = vertex;
    desc.fragmentFunction = fragment;
    MTLRenderPipelineColorAttachmentDescriptor *c = desc.colorAttachments[0];
    c.pixelFormat = format;
    c.blendingEnabled = blend != CRUMB_BLEND_NONE;
    if (blend == CRUMB_BLEND_MULTIPLY) {
        c.sourceRGBBlendFactor = MTLBlendFactorDestinationColor;
        c.sourceAlphaBlendFactor = MTLBlendFactorDestinationAlpha;
    } else {
        MTLBlendFactor dst =
            blend == CRUMB_BLEND_OVER ? MTLBlendFactorOneMinusSourceAlpha : MTLBlendFactorOne;
        c.destinationRGBBlendFactor = dst;
        c.destinationAlphaBlendFactor = dst;
    }
    NSError *error = nil;
    id<MTLRenderPipelineState> p = [device newRenderPipelineStateWithDescriptor:desc error:&error];
    if (!p)
        fprintf(stderr, "CRuMB Metal pipeline: %s\n", error.localizedDescription.UTF8String);
    return p;
}

static id<MTLTexture> texture(int width, int height, MTLPixelFormat format, const void *data) {
    MTLTextureDescriptor *desc = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format
                                                                                    width:width
                                                                                   height:height
                                                                                mipmapped:NO];
    desc.storageMode = MTLStorageModeShared;
    desc.usage = MTLTextureUsageShaderRead | (data ? 0 : MTLTextureUsageRenderTarget);
    id<MTLTexture> t = [device newTextureWithDescriptor:desc];
    if (data)
        [t replaceRegion:MTLRegionMake2D(0, 0, width, height)
             mipmapLevel:0
               withBytes:data
             bytesPerRow:width * 4];
    return t;
}

static void waitFor(id<MTLCommandBuffer> cb) {
    if (!cb)
        return;
    [cb waitUntilCompleted];
    if (cb.error) {
        fprintf(stderr, "CRuMB Metal: %s\n", cb.error.localizedDescription.UTF8String);
        exit(EXIT_FAILURE);
    }
}

static void begin(void) {
    if (commands)
        return;
    waitFor(submitted[slot]);
    submitted[slot] = nil;
    commands = [queue commandBuffer];
    used = 0;
    memset(captures, 0xff, spk_shader_count * sizeof(*captures));
}

static id<MTLRenderCommandEncoder> pass(id<MTLTexture> dst, MTLLoadAction load, double alpha) {
    MTLRenderPassDescriptor *desc = [MTLRenderPassDescriptor renderPassDescriptor];
    desc.colorAttachments[0].texture = dst;
    desc.colorAttachments[0].loadAction = load;
    desc.colorAttachments[0].storeAction = MTLStoreActionStore;
    desc.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, alpha);
    return [commands renderCommandEncoderWithDescriptor:desc];
}

static void endPass(void) {
    [encoder endEncoding];
    encoder = nil;
}

void crumb_metal_end_frame(void) {
    @autoreleasepool {
        if (!commands)
            return;
        endPass();
        if (profile)
            [commands addCompletedHandler:^(id<MTLCommandBuffer> cb) {
              fprintf(stderr, "CRuMB GPU %.4f ms\n", (cb.GPUEndTime - cb.GPUStartTime) * 1000);
            }];
        [commands commit];
        latest = submitted[slot] = commands;
        slot = (slot + 1) % SLOTS;
        commands = nil;
    }
}

int crumb_metal_init(void) {
    @autoreleasepool {
        device = MTLCreateSystemDefaultDevice();
        if (!device) {
            fprintf(stderr, "CRuMB Metal unavailable; set SPECK_GPU=0 for CPU rendering\n");
            return 1;
        }
        queue = [device newCommandQueue];
        profile = getenv("SPECK_GPU_TIMING") != NULL;
        MTLCompileOptions *options = [MTLCompileOptions new];
        if (@available(macOS 15.0, *))
            options.mathMode = MTLMathModeFast;
        NSError *error = nil;
        NSString *source =
            [[NSString stringWithUTF8String:spk_metal_source] stringByAppendingString:stages];
        id<MTLLibrary> library = [device newLibraryWithSource:source options:options error:&error];
        if (!library) {
            fprintf(stderr, "CRuMB Metal source: %s\n", error.localizedDescription.UTF8String);
            return 1;
        }
        id<MTLFunction> vertex = [library newFunctionWithName:@"crumbQuad"];
        NSMutableArray *states = [NSMutableArray array];
        for (int i = CRUMB_SOLID; i < spk_shader_count; i++) {
            NSString *name =
                i < 0 ? @"crumbSolid" : [NSString stringWithUTF8String:spk_shaders[i].metal_name];
            id<MTLFunction> fragment = [library newFunctionWithName:name];
            if (!fragment) {
                fprintf(stderr, "CRuMB missing Metal function %s\n", name.UTF8String);
                return 1;
            }
            for (int format = 0; format < 2; format++) {
                for (int blend = 0; blend < 4; blend++) {
                    id<MTLRenderPipelineState> p = pipeline(
                        vertex, fragment,
                        format ? MTLPixelFormatRGBA16Float : MTLPixelFormatRGBA8Unorm, blend);
                    if (!p)
                        return 1;
                    [states addObject:p];
                }
            }
        }
        pipelines = states;
        displayPipeline = pipeline(vertex, [library newFunctionWithName:@"crumbDisplay"],
                                   MTLPixelFormatBGRA8Unorm, 0);
        captures = calloc(spk_shader_count, sizeof(*captures));
        screen = texture(CRUMB_FRAMEBUFFER_WIDTH, CRUMB_FRAMEBUFFER_HEIGHT,
                         MTLPixelFormatRGBA8Unorm, NULL);
        uint32_t zero = 0;
        black = texture(1, 1, MTLPixelFormatRGBA8Unorm, &zero);
        if (!queue || !displayPipeline || !captures || !screen || !black)
            return 1;
        for (int i = 0; i < SLOTS; i++) {
            arena[i] = [device newBufferWithLength:ARENA_BYTES
                                           options:MTLResourceStorageModeShared];
            if (!arena[i])
                return 1;
        }
        begin();
        for (int i = 0; i < CRUMB_TEXTURES; i++) {
            images[i] = black;
            if (i >= spk_image_count)
                continue;
            const struct crumb_image_desc *d = spk_images + i;
            images[i] =
                texture(d->width, d->height,
                        d->rgba ? MTLPixelFormatRGBA8Unorm : MTLPixelFormatRGBA16Float, d->rgba);
            if (!images[i])
                return 1;
            if (!d->rgba)
                [pass(images[i], MTLLoadActionClear, 0) endEncoding];
        }
        return 0;
    }
}

static bool unchanged(const struct crumb_shader_desc *s, const uint8_t *last) {
    for (uint32_t i = 0; i < s->global_count; i++) {
        const struct crumb_global_slice *g = s->globals + i;
        if (memcmp(last + g->offset, g->source, g->size))
            return false;
    }
    return true;
}

// Apple GPUs allow 16-byte offsets for constant buffers. Leave a valid
// binding even when the shader has an empty parameter or globals struct.
static NSUInteger aligned(NSUInteger size) { return size ? (size + 15) & ~(NSUInteger)15 : 16; }

void crumb_metal_draw(struct crumb_draw job) {
    @autoreleasepool {
        begin();
        const struct crumb_shader_desc *s = job.shader < 0 ? NULL : spk_shaders + job.shader;
        NSUInteger size = s ? s->params_size : 16;
        NSUInteger needed = aligned(size) + aligned(s ? s->globals_size : 0);
        if (used + needed > arena[slot].length) {
            // Previously encoded draws retain the old buffer until completion.
            arena[slot] = [device newBufferWithLength:MAX(needed, arena[slot].length * 2)
                                              options:MTLResourceStorageModeShared];
            if (!arena[slot])
                abort();
            used = 0;
            memset(captures, 0xff, spk_shader_count * sizeof(*captures));
        }
        uint8_t *base = arena[slot].contents;
        NSUInteger params = used, globals = used;
        if (size)
            memcpy(base + params, job.params, size);
        used += aligned(size);
        if (s) {
            globals = captures[job.shader];
            if (globals == NSUIntegerMax || !unchanged(s, base + globals)) {
                captures[job.shader] = globals = used;
                crumb_capture(s, base + globals);
                used += aligned(s->globals_size);
            }
            if (job.target >= 0 && s->feedback) {
                int hazard = s->feedback(job.target, base + params, base + globals);
                if (hazard > 0) {
                    fprintf(stderr, "CRuMB shader %d samples its own target %d, skipping draw\n",
                            job.shader, job.target);
                    return;
                }
                if (hazard < 0) {
                    crumb_metal_end_frame();
                    waitFor(latest);
                    crumb_cpu_fallback(job);
                    return;
                }
            }
        }
        if (!encoder || target != job.target) {
            endPass();
            target = job.target;
            encoder = pass(target < 0 ? screen : images[target], MTLLoadActionLoad, 0);
            id<MTLTexture> __unsafe_unretained bindings[CRUMB_TEXTURES];
            for (int i = 0; i < CRUMB_TEXTURES; i++)
                bindings[i] = i == target ? black : images[i];
            [encoder setFragmentTextures:bindings withRange:NSMakeRange(0, CRUMB_TEXTURES)];
        }
        [encoder setRenderPipelineState:pipelines[(job.shader + 1) * 8 + (target < 0 ? 0 : 4) +
                                                  job.blend]];
        [encoder setScissorRect:(MTLScissorRect){job.left, job.top, job.right - job.left,
                                                 job.bottom - job.top}];
        [encoder setFragmentBuffer:arena[slot] offset:params atIndex:0];
        if (s)
            [encoder setFragmentBuffer:arena[slot] offset:globals atIndex:1];
        [encoder drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4];
    }
}

void crumb_metal_transfer(int image, void *bytes, bool upload) {
    id<MTLTexture> t = images[image];
    MTLRegion region = MTLRegionMake2D(0, 0, t.width, t.height);
    if (upload)
        [t replaceRegion:region mipmapLevel:0 withBytes:bytes bytesPerRow:t.width * 8];
    else
        [t getBytes:bytes bytesPerRow:t.width * 8 fromRegion:region mipmapLevel:0];
}

void crumb_metal_read(unsigned char *rgb) {
    @autoreleasepool {
        crumb_metal_end_frame();
        waitFor(latest);
        [screen getBytes:pixels
             bytesPerRow:screen.width * 4
              fromRegion:MTLRegionMake2D(0, 0, screen.width, screen.height)
             mipmapLevel:0];
        for (int i = 0; i < CRUMB_FRAMEBUFFER_WIDTH * CRUMB_FRAMEBUFFER_HEIGHT; i++)
            memcpy(rgb + i * 3, pixels[i], 3);
    }
}

void crumb_metal_attach(CAMetalLayer *layer) {
    layer.device = device;
    layer.pixelFormat = MTLPixelFormatBGRA8Unorm;
    layer.displaySyncEnabled = YES;
    layer.opaque = YES;
}

void crumb_metal_present(CAMetalLayer *layer) {
    id<CAMetalDrawable> drawable = [layer nextDrawable];
    if (!drawable)
        return;
    begin();
    endPass();
    double w = drawable.texture.width, h = drawable.texture.height;
    double scale = fmin(w / screen.width, h / screen.height);
    double dw = screen.width * scale, dh = screen.height * scale;
    id<MTLRenderCommandEncoder> e = pass(drawable.texture, MTLLoadActionClear, 1);
    [e setViewport:(MTLViewport){(w - dw) / 2, (h - dh) / 2, dw, dh, 0, 1}];
    [e setRenderPipelineState:displayPipeline];
    [e setFragmentTexture:screen atIndex:0];
    [e drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4];
    [e endEncoding];
    [commands presentDrawable:drawable];
}

void crumb_metal_shutdown(void) {
    @autoreleasepool {
        crumb_metal_end_frame();
        waitFor(latest);
        for (int i = 0; i < SLOTS; i++) {
            arena[i] = nil;
            submitted[i] = nil;
        }
        for (int i = 0; i < CRUMB_TEXTURES; i++)
            images[i] = nil;
        latest = nil;
        screen = black = nil;
        displayPipeline = nil;
        pipelines = nil;
        queue = nil;
        device = nil;
        free(captures);
    }
}
