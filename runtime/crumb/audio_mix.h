#ifndef CRUMB_AUDIO_MIX_H
#define CRUMB_AUDIO_MIX_H

#include <stdbool.h>

void crumb_play(int sound, float volume, float pan, float pitch);
void crumb_channel_play(int channel, int sound, float volume, bool looped);
void crumb_channel_stop(int channel, float fade_seconds);
void crumb_channel_volume(int channel, float volume, float seconds);
void crumb_channel_lowpass(int channel, float hertz, float seconds);
float crumb_channel_position(int channel);
void crumb_master_volume(float volume, float seconds);

#endif
