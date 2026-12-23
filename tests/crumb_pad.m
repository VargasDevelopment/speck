#include "crumb_internal.h"
#include <assert.h>
#import "../runtime/crumb/present_pad.m"

int main(void) {
    @autoreleasepool {
        crumb_input_reset();
        GCController *pad = [GCController controllerWithExtendedGamepad];
        [pad.extendedGamepad.buttonA setValue:1];
        [pad.extendedGamepad.rightTrigger setValue:.75f];
        [pad.extendedGamepad.leftThumbstick setValueForXAxis:-.5f yAxis:.25f];
        sample_controllers(@[ pad ]);
        assert(crumb_pad_connected() && crumb_pad_pressed(0));
        assert(crumb_pad_axis(0) == -.5f && crumb_pad_axis(1) == -.25f);
        assert(crumb_pad_axis(5) == .75f);
        crumb_input_begin_frame();
        sample_controllers(@[ pad ]);
        assert(crumb_pad_down(0) && !crumb_pad_pressed(0));
        sample_controllers(@[]);
        assert(!crumb_pad_connected() && crumb_pad_released(0));
        assert(crumb_pad_axis(5) == 0);
    }
}
