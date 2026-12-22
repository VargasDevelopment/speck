#include "gfx_internal.h"
#import <CoreHaptics/CoreHaptics.h>
#import <GameController/GameController.h>

static GCController *controller;
static CHHapticEngine *motors[2];
static id<CHHapticPatternPlayer> players[2];

static void disconnect(void) {
    for (int i = 0; i < 2; i++) {
        [players[i] stopAtTime:0 error:NULL];
        [motors[i] stopWithCompletionHandler:nil];
        players[i] = nil;
        motors[i] = nil;
    }
    controller = nil;
}

static void sample_controllers(NSArray<GCController *> *pads) {
    if (!controller || ![pads containsObject:controller]) {
        if (controller)
            disconnect();
        for (GCController *pad in pads) {
            if (pad.extendedGamepad) {
                controller = pad;
                break;
            }
        }
    }
    GCExtendedGamepad *p = controller.extendedGamepad;
    if (!p) {
        crumb_input_pad(false, 0, NULL);
        return;
    }
    GCControllerButtonInput *inputs[] = {p.buttonA,
                                         p.buttonB,
                                         p.buttonX,
                                         p.buttonY,
                                         p.leftShoulder,
                                         p.rightShoulder,
                                         p.leftTrigger,
                                         p.rightTrigger,
                                         p.dpad.up,
                                         p.dpad.down,
                                         p.dpad.left,
                                         p.dpad.right,
                                         p.buttonMenu,
                                         p.buttonOptions,
                                         p.leftThumbstickButton,
                                         p.rightThumbstickButton};
    uint16_t buttons = 0;
    for (int i = 0; i < 16; i++)
        if (inputs[i].pressed)
            buttons |= 1u << i;
    float axes[] = {p.leftThumbstick.xAxis.value,  -p.leftThumbstick.yAxis.value,
                    p.rightThumbstick.xAxis.value, -p.rightThumbstick.yAxis.value,
                    p.leftTrigger.value,           p.rightTrigger.value};
    crumb_input_pad(true, buttons, axes);
}

void crumb_poll_pad(bool active) {
    sample_controllers(active ? GCController.controllers : nil);
}

void crumb_rumble(float low, float high, float seconds) {
    @autoreleasepool {
        GCDeviceHaptics *haptics = controller.haptics;
        if (!haptics)
            return;
        bool split = [haptics.supportedLocalities containsObject:GCHapticsLocalityLeftHandle] &&
                     [haptics.supportedLocalities containsObject:GCHapticsLocalityRightHandle];
        for (int i = 0; i < (split ? 2 : 1); i++) {
            [players[i] stopAtTime:0 error:NULL];
            players[i] = nil;
            float strength = split ? (i ? high : low) : fmaxf(low, high);
            if (!(strength > 0 && seconds > 0))
                continue;
            if (!motors[i]) {
                GCHapticsLocality locality =
                    split ? (i ? GCHapticsLocalityRightHandle : GCHapticsLocalityLeftHandle)
                          : GCHapticsLocalityDefault;
                motors[i] = [haptics createEngineWithLocality:locality];
            }
            if (![motors[i] startAndReturnError:NULL])
                continue;
            CHHapticEventParameter *intensity = [[CHHapticEventParameter alloc]
                initWithParameterID:CHHapticEventParameterIDHapticIntensity
                              value:fminf(1, strength)];
            CHHapticEventParameter *sharpness = [[CHHapticEventParameter alloc]
                initWithParameterID:CHHapticEventParameterIDHapticSharpness
                              value:split ? i : (high > low)];
            CHHapticEvent *event =
                [[CHHapticEvent alloc] initWithEventType:CHHapticEventTypeHapticContinuous
                                              parameters:@[ intensity, sharpness ]
                                            relativeTime:0
                                                duration:seconds];
            CHHapticPattern *pattern = [[CHHapticPattern alloc] initWithEvents:@[ event ]
                                                                    parameters:@[]
                                                                         error:NULL];
            if (!pattern)
                continue;
            players[i] = [motors[i] createPlayerWithPattern:pattern error:NULL];
            [players[i] startAtTime:0 error:NULL];
        }
    }
}
