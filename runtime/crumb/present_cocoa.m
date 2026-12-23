#include "crumb.h"
#include "crumb_internal.h"
#include "gfx_internal.h"
#import <QuartzCore/QuartzCore.h>

#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>

#include <stdlib.h>

static NSWindow *crumb_window = nil;
static NSView *crumb_view = nil;
static NSObject<NSWindowDelegate> *crumb_window_delegate = nil;
static int crumb_window_closed = 0;
static bool cursor_hidden;
static bool dispatching_to_key_window;
#ifdef CRUMB_DISPLAY_LINK
static CADisplayLink *display_link;
static bool tick;
#endif

static void set_cursor_hidden(bool hidden) {
    if (hidden == cursor_hidden)
        return;
    if (hidden)
        [NSCursor hide];
    else
        [NSCursor unhide];
    cursor_hidden = hidden;
}

static void restore_cursor(void) { set_cursor_hidden(false); }

static NSRect display_rect(NSView *view) {
    NSSize size = [view convertRectToBacking:view.bounds].size;
#ifdef CRUMB_METAL
    if (crumb_gpu)
        return crumb_display_rect(size, CRUMB_METAL_VIEWPORT);
#endif
#ifdef CRUMB_GFX
    return crumb_display_rect(size, CRUMB_SMOOTH);
#else
    return crumb_display_rect(size, CRUMB_PIXEL);
#endif
}

static void set_pointer(NSPoint point, NSRect target) {
    if (NSIsEmptyRect(target))
        return;
    /* AppKit's unflipped view has its origin at the bottom left. */
    crumb_input_set_pointer((point.x - NSMinX(target)) * CRUMB_FRAMEBUFFER_WIDTH / NSWidth(target),
                            (NSMaxY(target) - point.y) * CRUMB_FRAMEBUFFER_HEIGHT / NSHeight(target));
}

static NSPoint pointer_in_view(void) {
    return [crumb_view convertPoint:crumb_window.mouseLocationOutsideOfEventStream fromView:nil];
}

static void update_cursor(void) {
    bool fullscreen = (crumb_window.styleMask & NSWindowStyleMaskFullScreen) != 0;
    set_cursor_hidden(crumb_window.isKeyWindow && !crumb_cursor_visible(fullscreen) &&
                      NSPointInRect(pointer_in_view(), crumb_view.bounds));
}

struct crumb_macos_key_mapping {
    unsigned short code;
    unsigned int modifier_mask;
};

static const struct crumb_macos_key_mapping crumb_macos_keys[CRUMB_KEY_COUNT] = {
#define SPECK_KEY(suffix, variant, id, browser, macos, modifier)                                   \
    [CRUMB_KEY_##suffix] = {macos, modifier},
#include "keys.def"
#undef SPECK_KEY
};

static int crumb_key_for_macos_code(unsigned short key_code) {
    /* 65535 is the catalog's unavailable sentinel, never an event mapping. */
    if (key_code == 65535) {
        return -1;
    }
    for (int key = 0; key < CRUMB_KEY_COUNT; key += 1) {
        if (crumb_macos_keys[key].code == key_code) {
            return key;
        }
    }
    return -1;
}

@interface CrumbFramebufferView : NSView
@end

@implementation CrumbFramebufferView

- (BOOL)acceptsFirstResponder {
    return YES;
}

- (BOOL)acceptsFirstMouse:(NSEvent *)event {
    (void)event;
    return NO;
}

- (void)mouseDown:(NSEvent *)event {
    if (dispatching_to_key_window)
        crumb_input_set_mouse((int)event.buttonNumber, true);
}

- (void)mouseUp:(NSEvent *)event {
    crumb_input_set_mouse((int)event.buttonNumber, false);
}

- (void)rightMouseDown:(NSEvent *)event { [self mouseDown:event]; }
- (void)rightMouseUp:(NSEvent *)event { [self mouseUp:event]; }
- (void)otherMouseDown:(NSEvent *)event { [self mouseDown:event]; }
- (void)otherMouseUp:(NSEvent *)event { [self mouseUp:event]; }

- (void)mouseExited:(NSEvent *)event {
    (void)event;
    restore_cursor();
}

- (void)keyDown:(NSEvent *)event {
    const int key = crumb_key_for_macos_code([event keyCode]);

    if (key >= 0) {
        if (![event isARepeat]) {
            crumb_input_set_key(key, 1);
        }
        return;
    }
    [super keyDown:event];
}

- (void)keyUp:(NSEvent *)event {
    const int key = crumb_key_for_macos_code([event keyCode]);

    if (key >= 0) {
        crumb_input_set_key(key, 0);
        return;
    }
    [super keyUp:event];
}

- (void)flagsChanged:(NSEvent *)event {
    const int key = crumb_key_for_macos_code([event keyCode]);

    if (key >= 0 && crumb_macos_keys[key].modifier_mask != 0) {
        /* Aggregate flags stay set while either side is held. Device masks
           distinguish a left release from a still-held right modifier. */
        const NSUInteger mask = crumb_macos_keys[key].modifier_mask;
        crumb_input_set_key(key, ([event modifierFlags] & mask) != 0);
        return;
    }
    [super flagsChanged:event];
}

- (BOOL)isOpaque {
    return YES;
}

- (void)drawRect:(NSRect)dirty_rect {
#ifdef CRUMB_METAL
    if (crumb_gpu)
        return;
#endif
    const unsigned char *pixels = crumb_framebuffer_pixels();
    const NSRect bounds = [self bounds];
    const NSRect target = [self convertRectFromBacking:display_rect(self)];
    CGContextRef context;
    CGColorSpaceRef color_space;
    CGDataProviderRef provider;
    CGImageRef image;

    (void)dirty_rect;
    [[NSColor blackColor] setFill];
    NSRectFill(bounds);

    context = [[NSGraphicsContext currentContext] CGContext];
    color_space = CGColorSpaceCreateDeviceRGB();
    provider = CGDataProviderCreateWithData(NULL, pixels, CRUMB_FRAMEBUFFER_BYTES, NULL);
    if (context == NULL || color_space == NULL || provider == NULL) {
        if (provider != NULL) {
            CGDataProviderRelease(provider);
        }
        if (color_space != NULL) {
            CGColorSpaceRelease(color_space);
        }
        return;
    }
    image = CGImageCreate(CRUMB_FRAMEBUFFER_WIDTH, CRUMB_FRAMEBUFFER_HEIGHT, 8, 24,
                          CRUMB_FRAMEBUFFER_STRIDE, color_space, (CGBitmapInfo)kCGImageAlphaNone,
                          provider, NULL, false, kCGRenderingIntentDefault);
    if (image != NULL) {
#ifdef CRUMB_GFX
        CGContextSetInterpolationQuality(context, kCGInterpolationHigh);
#else
        CGContextSetInterpolationQuality(context, kCGInterpolationNone);
#endif
        CGContextSetShouldAntialias(context, false);
        CGContextDrawImage(context, NSRectToCGRect(target), image);
        CGImageRelease(image);
    }
    CGDataProviderRelease(provider);
    CGColorSpaceRelease(color_space);
}

@end

@interface CrumbWindowDelegate : NSObject <NSWindowDelegate>
@end

@implementation CrumbWindowDelegate
#ifdef CRUMB_DISPLAY_LINK
- (void)displayTick:(CADisplayLink *)link {
    (void)link;
    if (tick)
        return;
    tick = true;
    // Wake nextEventMatchingMask without polling or sleeping past the vsync.
    [NSApp postEvent:[NSEvent otherEventWithType:NSEventTypeApplicationDefined
                                        location:NSZeroPoint
                                   modifierFlags:0
                                       timestamp:0
                                    windowNumber:0
                                         context:nil
                                         subtype:0
                                           data1:0
                                           data2:0]
             atStart:NO];
}
#endif

- (void)windowDidEnterFullScreen:(NSNotification *)notification {
    (void)notification;
    update_cursor();
}

- (void)windowWillExitFullScreen:(NSNotification *)notification {
    (void)notification;
    set_cursor_hidden(false);
}

- (void)windowDidBecomeKey:(NSNotification *)notification {
    (void)notification;
    update_cursor();
}

- (void)windowWillClose:(NSNotification *)notification {
    (void)notification;
    crumb_input_release_all();
    restore_cursor();
    crumb_window_closed = 1;
}

- (void)windowDidResignKey:(NSNotification *)notification {
    (void)notification;
    crumb_input_release_all();
    set_cursor_hidden(false);
#ifdef CRUMB_PADS
    crumb_poll_pad(false);
#endif
}

@end

int crumb_present_init(void) {
    @autoreleasepool {
        const NSWindowStyleMask style = NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                                        NSWindowStyleMaskMiniaturizable |
                                        NSWindowStyleMaskResizable;
        NSRect content_rect = NSMakeRect(0.0, 0.0, 960.0, 540.0);

        [NSApplication sharedApplication];
        // A bundled application can start with the desired policy already set.
        if ([NSApp activationPolicy] != NSApplicationActivationPolicyRegular &&
            ![NSApp setActivationPolicy:NSApplicationActivationPolicyRegular]) {
            return CRUMB_PRESENT_ERROR;
        }
        [NSApp finishLaunching];
        if (CRUMB_FRAMEBUFFER_WIDTH > 960 || CRUMB_FRAMEBUFFER_HEIGHT > 540) {
            NSSize size = NSScreen.mainScreen.visibleFrame.size;
            CGFloat scale = .8 * fmin(size.width / CRUMB_FRAMEBUFFER_WIDTH,
                                      size.height / CRUMB_FRAMEBUFFER_HEIGHT);
            content_rect.size = NSMakeSize(round(scale * CRUMB_FRAMEBUFFER_WIDTH),
                                           round(scale * CRUMB_FRAMEBUFFER_HEIGHT));
        }

        crumb_window = [[NSWindow alloc] initWithContentRect:content_rect
                                                   styleMask:style
                                                     backing:NSBackingStoreBuffered
                                                       defer:NO];
        crumb_view = [[CrumbFramebufferView alloc] initWithFrame:content_rect];
        crumb_window_delegate = [[CrumbWindowDelegate alloc] init];
        if (crumb_window == nil || crumb_view == nil || crumb_window_delegate == nil) {
            crumb_present_shutdown();
            return CRUMB_PRESENT_ERROR;
        }
        [crumb_window setReleasedWhenClosed:NO];
        [crumb_window setDelegate:crumb_window_delegate];
        [crumb_window setCollectionBehavior:NSWindowCollectionBehaviorFullScreenPrimary];
#ifdef CRUMB_METAL
        if (crumb_gpu) {
            CAMetalLayer *layer = [CAMetalLayer layer];
            crumb_metal_attach(layer);
            crumb_view.layer = layer;
            crumb_view.wantsLayer = YES;
        }
#endif
        [crumb_window setContentView:crumb_view];
        NSTrackingAreaOptions options = NSTrackingMouseEnteredAndExited | NSTrackingInVisibleRect |
                                        NSTrackingActiveInKeyWindow | NSTrackingEnabledDuringMouseDrag;
        NSTrackingArea *area = [[NSTrackingArea alloc] initWithRect:NSZeroRect options:options
                                                             owner:crumb_view userInfo:nil];
        [crumb_view addTrackingArea:area];
        [area release];
        atexit(restore_cursor);
        [crumb_window setContentMinSize:NSMakeSize(320.0, 180.0)];
        NSString *title = [NSString stringWithUTF8String:spk_game_title];
        [crumb_window setTitle:title.length ? title : @"Speck"];
        [crumb_window center];
        [crumb_window makeKeyAndOrderFront:nil];
        [crumb_window makeFirstResponder:crumb_view];
        [NSApp activate];
        crumb_window_closed = 0;
#ifdef CRUMB_DISPLAY_LINK
        if (@available(macOS 14.0, *)) {
            display_link = [[crumb_view displayLinkWithTarget:crumb_window_delegate
                                                     selector:@selector(displayTick:)] retain];
            display_link.preferredFrameRateRange = (CAFrameRateRange){60, 60, 60};
            [display_link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSDefaultRunLoopMode];
        }
        tick = false;
#endif
#ifdef CRUMB_PADS
        crumb_poll_pad(true);
#endif
    }
    return CRUMB_PRESENT_CONTINUE;
}

int crumb_present_poll(void) {
    @autoreleasepool {
#ifdef CRUMB_DISPLAY_LINK
        // A covered window may stop receiving display callbacks.
        NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:display_link ? .1 : 1.0 / 60];
#endif
        for (;;) {
            @autoreleasepool {
                NSDate *until = [NSDate distantPast];
#ifdef CRUMB_DISPLAY_LINK
                if (crumb_platform_should_stop())
                    return CRUMB_PRESENT_STOP;
                if (crumb_window.isMiniaturized) {
                    until = [NSDate dateWithTimeIntervalSinceNow:.1];
                } else if (!tick) {
                    until = deadline;
                }
#endif
                NSEvent *event = [NSApp nextEventMatchingMask:NSEventMaskAny
                                                    untilDate:until
                                                       inMode:NSDefaultRunLoopMode
                                                      dequeue:YES];
                if (event) {
                    NSUInteger chord = NSEventModifierFlagCommand | NSEventModifierFlagControl;
                    if (event.type == NSEventTypeKeyDown &&
                        (event.keyCode == 103 ||
                         (event.keyCode == 3 && (event.modifierFlags & chord) == chord))) {
                        if (!event.isARepeat)
                            [crumb_window toggleFullScreen:nil];
                    } else {
                        // Dispatch can activate the window before the view sees the click.
                        dispatching_to_key_window = crumb_window.isKeyWindow && NSApp.isActive;
                        [NSApp sendEvent:event];
                        dispatching_to_key_window = false;
                    }
                }
                if (crumb_window_closed)
                    return CRUMB_PRESENT_STOP;
                if (!event && !crumb_window.isMiniaturized)
                    break;
            }
        }
#ifdef CRUMB_DISPLAY_LINK
        tick = false;
#endif
        [NSApp updateWindows];
        if (crumb_window.isKeyWindow)
            set_pointer([crumb_view convertPointToBacking:pointer_in_view()], display_rect(crumb_view));
#ifdef CRUMB_PADS
        crumb_poll_pad(crumb_window.isKeyWindow);
#endif
    }
    return CRUMB_PRESENT_CONTINUE;
}

int crumb_present(void) {
    @autoreleasepool {
        update_cursor();
#ifdef CRUMB_METAL
        if (crumb_gpu) {
            CAMetalLayer *layer = (CAMetalLayer *)crumb_view.layer;
            NSSize size = [crumb_view convertRectToBacking:crumb_view.bounds].size;
            layer.contentsScale = crumb_window.backingScaleFactor;
            if (!CGSizeEqualToSize(layer.drawableSize, size))
                layer.drawableSize = size;
            if (size.width && size.height)
                crumb_metal_present(layer);
            return CRUMB_PRESENT_CONTINUE;
        }
#endif
        [crumb_view setNeedsDisplay:YES];
        [crumb_view displayIfNeeded];
    }
    return CRUMB_PRESENT_CONTINUE;
}

void crumb_present_shutdown(void) {
    @autoreleasepool {
        crumb_input_release_all();
        set_cursor_hidden(false);
#ifdef CRUMB_DISPLAY_LINK
        [display_link invalidate];
        [display_link release];
        display_link = nil;
#endif
#ifdef CRUMB_PADS
        crumb_poll_pad(false);
#endif
        if (crumb_window != nil) {
            [crumb_window setDelegate:nil];
            [crumb_window orderOut:nil];
            [crumb_window close];
        }
        [crumb_view release];
        [crumb_window release];
        [crumb_window_delegate release];
        crumb_view = nil;
        crumb_window = nil;
        crumb_window_delegate = nil;
        crumb_window_closed = 1;
    }
}
