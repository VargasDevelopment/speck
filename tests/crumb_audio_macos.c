/* Exercise the actual adapter against a deterministic failing audio driver. */
#define AudioComponentFindNext test_find
#define AudioComponentInstanceNew test_new
#define AudioUnitSetProperty test_set
#define AudioUnitInitialize test_initialize
#define AudioOutputUnitStart test_start
#define AudioOutputUnitStop test_stop
#define AudioUnitUninitialize test_uninitialize
#define AudioComponentInstanceDispose test_dispose
#include "../runtime/crumb/audio_macos.c"
#include "crumb.h"

#include <assert.h>
#include <string.h>

int32_t spk_uses_stereo;
static AURenderCallbackStruct callback;
static int fail_at, operation, live, disposals;
static int16_t pcm[2 * 4096 + 2];

int spk_sound_channels(int handle) {
    (void)handle;
    return 1;
}

int spk_sound_lookup(int handle, const int16_t **data, unsigned int *sample_count) {
    static const int16_t sound[3] = {1, 2, 3};
    *data = sound;
    *sample_count = 3;
    return handle < 2;
}

static OSStatus step(void) { return ++operation == fail_at ? -1 : noErr; }

AudioComponent test_find(AudioComponent after, const AudioComponentDescription *wanted) {
    assert(after == NULL && wanted->componentSubType == kAudioUnitSubType_DefaultOutput);
    return step() == noErr ? (AudioComponent)(uintptr_t)1 : NULL;
}

OSStatus test_new(AudioComponent component, AudioUnit *unit) {
    assert(component != NULL && !live);
    if (step() != noErr)
        return -1;
    live = 1;
    *unit = (AudioUnit)(uintptr_t)1;
    return noErr;
}

OSStatus test_set(AudioUnit unit, AudioUnitPropertyID property, AudioUnitScope scope,
                  AudioUnitElement element, const void *data, UInt32 size) {
    assert(live && unit != NULL && scope == kAudioUnitScope_Input && element == 0);
    if (step() != noErr)
        return -1;
    if (property == kAudioUnitProperty_SetRenderCallback) {
        assert(size == sizeof callback);
        memcpy(&callback, data, size);
    } else {
        const AudioStreamBasicDescription *format = data;
        assert(property == kAudioUnitProperty_StreamFormat && size == sizeof *format);
        assert(format->mSampleRate == 48000 && format->mBitsPerChannel == 16);
        assert(format->mChannelsPerFrame == 1u + spk_uses_stereo &&
               format->mBytesPerFrame == 2u * format->mChannelsPerFrame);
    }
    return noErr;
}

OSStatus test_initialize(AudioUnit unit) {
    assert(live && unit != NULL);
    return step();
}

OSStatus test_start(AudioUnit unit) {
    assert(live && unit != NULL);
    return step();
}

/* What the device asks for is exactly what it gets, and nothing is written past it. */
static void pull(UInt32 frames) {
    const size_t samples = (size_t)frames * crumb_audio_channels();
    AudioBufferList list = {.mNumberBuffers = 1,
                            .mBuffers = {{.mDataByteSize = (UInt32)(samples * 2), .mData = pcm}}};
    int context = 0;
    AudioUnitRenderActionFlags flags = 0;
    const AudioTimeStamp time = {0};
    pcm[samples] = 12345;
    assert(callback.inputProc(&context, &flags, &time, 0, frames, &list) == noErr);
    assert(pcm[samples] == 12345);
}

OSStatus test_stop(AudioUnit unit) {
    assert(live && unit != NULL);
    /* A callback already arriving while stopping hears silence. */
    if (callback.inputProc != NULL) {
        pull(256);
        assert(pcm[100] == 0);
    }
    return noErr;
}

OSStatus test_uninitialize(AudioUnit unit) {
    assert(live && unit != NULL);
    return noErr;
}

OSStatus test_dispose(AudioUnit unit) {
    assert(live && unit != NULL);
    live = 0;
    callback.inputProc = NULL;
    ++disposals;
    return noErr;
}

int main(void) {
    /* Fail to find, create, set the format, set the callback, initialize, then start. */
    for (fail_at = 1; fail_at <= 6; ++fail_at) {
        const int previous = disposals;
        operation = 0;
        crumb_audio_init();
        assert(!live && disposals == previous + (fail_at > 2));
        crumb_tone(880.0f, 0.1f, 1.0f);
        int16_t silence[256];
        crumb_audio_render(silence, 256);
        for (int i = 0; i < 256; ++i)
            assert(silence[i] == 0);
        crumb_audio_shutdown();
        assert(disposals == previous + (fail_at > 2));
    }
    fail_at = 0;
    for (spk_uses_stereo = 0; spk_uses_stereo < 2; ++spk_uses_stereo) {
        crumb_audio_init();
        assert(live);
        crumb_tone(880.0f, 1.0f, 1.0f);
        const UInt32 asked[] = {512, 1130, 14, 4096};
        for (int i = 0; i < 4; ++i) {
            pull(asked[i]);
            const size_t last = (size_t)(asked[i] - 2) * crumb_audio_channels();
            assert(pcm[last] || pcm[last + 1] || pcm[last + 2]);
            if (spk_uses_stereo)
                assert(pcm[last] == pcm[last + 1]);
        }
        crumb_audio_shutdown();
        assert(!live);
    }
    return 0;
}
