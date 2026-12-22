#include "crumb.h"
#include "crumb_internal.h"

/* PPM and browser development never open an audio device on the game host. */
void crumb_audio_init(void) {}
void crumb_audio_shutdown(void) {}
void crumb_tone(float frequency, float seconds, float volume) {
    (void)frequency;
    (void)seconds;
    (void)volume;
}
void crumb_noise(float seconds, float volume) {
    (void)seconds;
    (void)volume;
}
void crumb_sound_play(int sound, float volume) {
    (void)sound;
    (void)volume;
}
void crumb_sound_pause(void) {}
void crumb_sound_resume(void) {}
void crumb_sound_stop(void) {}
float crumb_sound_position(void) { return 0.0f; }
void crumb_sound_seek(float seconds) { (void)seconds; }

#include "audio_internal.h"
#if __has_include("audio_mix.h")
#include "audio_mix.h"
#endif

void crumb_audio_begin_frame(void) {}
void crumb_audio_end_frame(void) {}
void crumb_play(int sound, float volume, float pan, float pitch) {
    (void)sound;
    (void)volume;
    (void)pan;
    (void)pitch;
}
void crumb_channel_play(int channel, int sound, float volume, bool looped) {
    (void)channel;
    (void)sound;
    (void)volume;
    (void)looped;
}
void crumb_channel_stop(int channel, float seconds) {
    (void)channel;
    (void)seconds;
}
void crumb_channel_volume(int channel, float volume, float seconds) {
    (void)channel;
    (void)volume;
    (void)seconds;
}
void crumb_channel_lowpass(int channel, float hertz, float seconds) {
    (void)channel;
    (void)hertz;
    (void)seconds;
}
float crumb_channel_position(int channel) {
    (void)channel;
    return 0.0f;
}
void crumb_master_volume(float volume, float seconds) {
    (void)volume;
    (void)seconds;
}
