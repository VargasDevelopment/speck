#include "audio_internal.h"
#include "crumb_internal.h"

#include <AudioToolbox/AudioToolbox.h>
#include <stdio.h>
#include <sys/mman.h>
#include <unistd.h>

extern int spk_sound_lookup(int handle, const int16_t **samples, unsigned int *sample_count);
extern int spk_sound_channels(int handle);

static AudioUnit output_unit;

/* The device names how many frames it needs, so there is no queue of ours to run dry. How many
 * that is depends on the device: headphones may take over a thousand at once. */
static OSStatus output_callback(void *context, AudioUnitRenderActionFlags *flags,
                                const AudioTimeStamp *time, UInt32 bus, UInt32 frames,
                                AudioBufferList *output) {
    (void)context;
    (void)flags;
    (void)time;
    (void)bus;
    crumb_audio_render(output->mBuffers[0].mData, frames);
    return noErr;
}

/* Sounds live in the executable and are read from disk when first touched, which must not happen
 * on the audio thread. This only asks for them; it does not wait. */
static void warm_sounds(void) {
    const uintptr_t page = (uintptr_t)getpagesize();
    const int16_t *samples;
    unsigned int count;

    for (int handle = 0; spk_sound_lookup(handle, &samples, &count); ++handle) {
        const uintptr_t start = (uintptr_t)samples & ~(page - 1);
        const uintptr_t end = (uintptr_t)(samples + (size_t)count * spk_sound_channels(handle));
        (void)madvise((void *)start, end - start, MADV_WILLNEED);
    }
}

void crumb_audio_shutdown(void) {
    crumb_audio_enable(0);
    if (output_unit != NULL) {
        /* Disposal is synchronous outside the callback, so none can follow it. */
        (void)AudioOutputUnitStop(output_unit);
        (void)AudioUnitUninitialize(output_unit);
        (void)AudioComponentInstanceDispose(output_unit);
        output_unit = NULL;
    }
    crumb_audio_reset();
}

void crumb_audio_init(void) {
    const UInt32 frame = (UInt32)(sizeof(int16_t) * (size_t)crumb_audio_channels());
    const AudioStreamBasicDescription format = {
        .mSampleRate = CRUMB_AUDIO_SAMPLE_RATE,
        .mFormatID = kAudioFormatLinearPCM,
        .mFormatFlags = kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
        .mBytesPerPacket = frame,
        .mFramesPerPacket = 1,
        .mBytesPerFrame = frame,
        .mChannelsPerFrame = (UInt32)crumb_audio_channels(),
        .mBitsPerChannel = 16};
    /* The default output follows the user from speakers to headphones and back. */
    const AudioComponentDescription wanted = {.componentType = kAudioUnitType_Output,
                                              .componentSubType = kAudioUnitSubType_DefaultOutput,
                                              .componentManufacturer = kAudioUnitManufacturer_Apple};
    const AURenderCallbackStruct callback = {.inputProc = output_callback};
    AudioComponent component;

    crumb_audio_shutdown();
    warm_sounds();
    component = AudioComponentFindNext(NULL, &wanted);
    if (component == NULL || AudioComponentInstanceNew(component, &output_unit) != noErr) {
        output_unit = NULL;
        goto failed;
    }
    if (AudioUnitSetProperty(output_unit, kAudioUnitProperty_StreamFormat, kAudioUnitScope_Input, 0,
                             &format, sizeof format) != noErr ||
        AudioUnitSetProperty(output_unit, kAudioUnitProperty_SetRenderCallback,
                             kAudioUnitScope_Input, 0, &callback, sizeof callback) != noErr ||
        AudioUnitInitialize(output_unit) != noErr) {
        goto failed;
    }
    crumb_audio_enable(1);
    if (AudioOutputUnitStart(output_unit) != noErr) {
        goto failed;
    }
    return;

failed:
    crumb_audio_shutdown();
    fputs("CRuMB could not initialize audio; continuing silently\n", stderr);
}
