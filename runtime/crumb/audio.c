#include "audio_internal.h"
#include "crumb.h"
#if __has_include("audio_mix.h")
#include "audio_mix.h"
#endif

#include <math.h>
#include <stdatomic.h>
#include <string.h>

_Static_assert(ATOMIC_INT_LOCK_FREE == 2, "audio needs lock-free integer atomics");

enum { COMMAND_SLOTS = CRUMB_AUDIO_COMMANDS + 1 };
enum { SOUND_COMMAND_SLOTS = 17 };

enum sound_command_kind { SOUND_PLAY, SOUND_SEEK };

struct effect {
    float frequency;
    float volume;
    unsigned int samples;
};

struct voice {
    struct effect effect;
    unsigned int position;
    float phase;
    uint32_t random;
};

struct sound_command {
    enum sound_command_kind kind;
    const int16_t *samples;
    unsigned int sample_count;
    unsigned int position;
    unsigned int epoch;
    unsigned int width;
    float volume;
};

struct backing_track {
    const int16_t *samples;
    unsigned int sample_count;
    unsigned int position;
    unsigned int epoch;
    unsigned int width;
    float volume;
};

extern int spk_sound_lookup(int handle, const int16_t **samples, unsigned int *sample_count);
#ifdef CRUMB_AUDIO_TEST_HOOKS
extern void crumb_audio_test_before_sound_play_publish(void);
#endif

static struct effect commands[COMMAND_SLOTS];
static atomic_uint read_index;
static atomic_uint write_index;
static atomic_int enabled;
/* Only the callback owns voices and the noise seed. */
static struct voice voices[CRUMB_AUDIO_VOICES];
static uint32_t noise_seed;
static struct sound_command sound_commands[SOUND_COMMAND_SLOTS];
static atomic_uint sound_read_index;
static atomic_uint sound_write_index;
static atomic_uint sound_epoch;
static atomic_uint sound_position;
static atomic_int sound_paused;
static atomic_int sound_stopped;
/* Only the callback owns the backing track. */
static struct backing_track backing_track;

/* Older game objects supply only spk_sound_lookup. */
__attribute__((weak)) int32_t spk_uses_stereo = 0;
__attribute__((weak)) int spk_sound_channels(int handle) {
    (void)handle;
    return 1;
}

int crumb_audio_channels(void) { return spk_uses_stereo ? 2 : 1; }

static unsigned int width(int handle) { return spk_sound_channels(handle) == 2 ? 2 : 1; }

enum { CHANNELS = 16, SHOTS = 32, MIX_SLOTS = 257, SLEW = 96 };
enum action { SHOT, START, STOP, GAIN, FILTER, MASTER };

struct clip {
    const int16_t *data;
    unsigned int frames, width;
    bool loop;
    float pitch, left, right;
};

struct mix_command {
    enum action action;
    int channel;
    float value;
    unsigned int duration;
    struct clip clip;
};

struct ramp {
    double value, target, step;
    unsigned int left;
};

struct player {
    struct clip clip;
    double cursor;
    uint64_t order;
    struct ramp gain, filter;
    float state[2], last[2], tail[2];
    unsigned int age, release;
    bool stopping;
};

static struct mix_command events[MIX_SLOTS];
static atomic_uint consumed, published, positions[CHANNELS];
/* Game thread only. */
static unsigned int pending;
static bool batching;
/* Render thread only. */
static struct player players[CHANNELS + SHOTS];
static struct ramp master;
static uint64_t serial;

static void reset_mix(void) {
    pending = 0;
    batching = false;
    atomic_store(&published, 0);
    atomic_store(&consumed, 0);
    for (int i = 0; i < CHANNELS; ++i)
        atomic_store(&positions[i], 0);
    memset(players, 0, sizeof players);
    master = (struct ramp){.value = 1};
    serial = 0;
}

void crumb_audio_begin_frame(void) { batching = true; }

void crumb_audio_end_frame(void) {
    batching = false;
    atomic_store_explicit(&published, pending, memory_order_release);
}

static void enqueue(struct mix_command event) {
    unsigned int next = (pending + 1) % MIX_SLOTS;
    if (!atomic_load_explicit(&enabled, memory_order_acquire) ||
        next == atomic_load_explicit(&consumed, memory_order_acquire))
        return;
    events[pending] = event;
    pending = next;
    if (!batching)
        crumb_audio_end_frame();
}

static bool valid(int channel) { return channel >= 0 && channel < CHANNELS; }

static bool lookup(int sound, struct clip *clip) {
    if (!spk_sound_lookup(sound, &clip->data, &clip->frames) || !clip->data || !clip->frames)
        return false;
    clip->width = width(sound);
    return true;
}

void crumb_play(int sound, float volume, float pan, float pitch) {
    struct mix_command event = {.action = SHOT};
    if (!isfinite(volume) || volume <= 0 || !isfinite(pan) || !isfinite(pitch) || pitch <= 0 ||
        !lookup(sound, &event.clip))
        return;
    float angle = (1 + fminf(1, fmaxf(-1, pan))) * 0.7853981634f;
    event.clip.left = fmaxf(0, cosf(angle));
    event.clip.right = sinf(angle);
    event.clip.pitch = pitch;
    event.value = fminf(volume, 1);
    enqueue(event);
}

void crumb_channel_play(int channel, int sound, float volume, bool looped) {
    struct mix_command event = {.action = START, .channel = channel};
    if (!valid(channel) || !isfinite(volume) || !lookup(sound, &event.clip))
        return;
    event.clip.left = event.clip.right = event.clip.pitch = 1;
    event.clip.loop = looped;
    event.value = fminf(1, fmaxf(0, volume));
    enqueue(event);
}

static void adjust(enum action action, int channel, float value, float seconds) {
    if (!valid(channel) || !isfinite(value) || !isfinite(seconds))
        return;
    enqueue((struct mix_command){
        .action = action,
        .channel = channel,
        .value = fminf(1, fmaxf(0, value)),
        .duration = (unsigned int)fmaxf(SLEW, fminf(3600, seconds) * CRUMB_AUDIO_SAMPLE_RATE)});
}

void crumb_channel_stop(int channel, float seconds) { adjust(STOP, channel, 0, seconds); }
void crumb_channel_volume(int channel, float volume, float seconds) {
    adjust(GAIN, channel, volume, seconds);
}
void crumb_channel_lowpass(int channel, float hertz, float seconds) {
    if (!isfinite(hertz))
        return;
    float a = hertz >= 20000 ? 1 : -expm1f(-6.2831853f * fmaxf(1, hertz) / CRUMB_AUDIO_SAMPLE_RATE);
    adjust(FILTER, channel, a, seconds);
}
void crumb_master_volume(float volume, float seconds) { adjust(MASTER, 0, volume, seconds); }

float crumb_channel_position(int channel) {
    if (!valid(channel) || !atomic_load_explicit(&enabled, memory_order_acquire))
        return 0;
    return (float)atomic_load_explicit(&positions[channel], memory_order_acquire) /
           CRUMB_AUDIO_SAMPLE_RATE;
}

static struct player *next_shot(void) {
    struct player *oldest = &players[CHANNELS];
    for (int i = CHANNELS; i < CHANNELS + SHOTS; ++i) {
        if (!players[i].clip.data)
            return &players[i];
        if (players[i].order < oldest->order)
            oldest = &players[i];
    }
    return oldest;
}

static void receive_mix(void) {
    unsigned int i = atomic_load_explicit(&consumed, memory_order_relaxed);
    unsigned int end = atomic_load_explicit(&published, memory_order_acquire);
    for (; i != end; i = (i + 1) % MIX_SLOTS) {
        struct mix_command e = events[i];
        struct player *p = e.action == SHOT ? next_shot() : &players[e.channel];
        if (e.action == START || e.action == SHOT) {
            /* Preserve continuity even on repeated steals within the same callback. */
            struct player next = {.clip = e.clip,
                                  .order = ++serial,
                                  .gain.value = e.value,
                                  .filter.value = 1,
                                  .last = {p->last[0], p->last[1]},
                                  .tail = {p->last[0], p->last[1]},
                                  .release = SLEW};
            *p = next;
        } else {
            struct ramp *r = e.action == MASTER   ? &master
                             : e.action == FILTER ? &p->filter
                                                  : &p->gain;
            if (e.action == STOP || e.action == GAIN)
                p->stopping = e.action == STOP;
            r->target = e.value;
            r->left = e.duration;
            r->step = (r->target - r->value) / r->left;
        }
    }
    atomic_store_explicit(&consumed, end, memory_order_release);
}

static float advance(struct ramp *r) {
    if (r->left)
        r->value = --r->left ? r->value + r->step : r->target;
    return r->value;
}

static void mix_player(struct player *p, float out[2]) {
    const struct clip *c = &p->clip;
    if (!c->data && !p->release)
        return;
    float gain = 0, a = 1, fraction = 0;
    size_t index = 0, next = 0;
    if (c->data) {
        index = (size_t)p->cursor;
        next = index + 1 < c->frames ? index + 1 : c->loop ? 0 : index;
        fraction = (float)(p->cursor - index);
        a = advance(&p->filter);
        gain = advance(&p->gain);
        if (p->age < SLEW)
            gain *= (float)++p->age / SLEW;
        if (!c->loop)
            gain *= fminf(1, (float)(c->frames - p->cursor) / c->pitch / SLEW);
    }
    for (int side = 0; side < 2; ++side) {
        float value = p->tail[side] * ((float)p->release / SLEW);
        if (c->data) {
            const int16_t *data = c->data + (c->width == 2 ? side : 0);
            float x = data[index * c->width];
            x += fraction * (data[next * c->width] - x);
            p->state[side] += a * (x - p->state[side]);
            value += p->state[side] * (gain / 32768) * (side ? c->right : c->left);
        }
        p->last[side] = value;
        out[side] += value;
    }
    if (p->release)
        --p->release;
    if (!c->data)
        return;
    p->cursor += c->pitch;
    if (p->stopping && !p->gain.left) {
        p->clip.data = NULL;
        p->cursor = 0;
    } else if (p->cursor >= c->frames) {
        if (c->loop)
            p->cursor = 0;
        else {
            p->clip.data = NULL;
            p->cursor = c->frames;
        }
    }
}

static int16_t limit(float x) {
    float over = fabsf(x) - 0.8f;
    if (over > 0)
        x = copysignf(0.8f + over / (1 + 5 * over), x);
    return (int16_t)(x * 32767);
}

void crumb_audio_enable(int value) { atomic_store_explicit(&enabled, value, memory_order_release); }

void crumb_audio_reset(void) {
    crumb_audio_enable(0);
    reset_mix();
    atomic_store_explicit(&read_index, 0, memory_order_relaxed);
    atomic_store_explicit(&write_index, 0, memory_order_relaxed);
    atomic_store_explicit(&sound_read_index, 0, memory_order_relaxed);
    atomic_store_explicit(&sound_write_index, 0, memory_order_relaxed);
    atomic_store_explicit(&sound_epoch, 0, memory_order_relaxed);
    atomic_store_explicit(&sound_position, 0, memory_order_relaxed);
    atomic_store_explicit(&sound_paused, 0, memory_order_relaxed);
    atomic_store_explicit(&sound_stopped, 1, memory_order_relaxed);
    memset(voices, 0, sizeof voices);
    memset(&backing_track, 0, sizeof backing_track);
    noise_seed = UINT32_C(0x12345678);
}

static void submit(float frequency, float seconds, float volume) {
    unsigned int write;
    unsigned int next;
    struct effect effect;

    if (!atomic_load_explicit(&enabled, memory_order_acquire) || !isfinite(seconds) ||
        !isfinite(volume) || seconds <= 0.0f || volume <= 0.0f) {
        return;
    }
    effect.frequency = frequency;
    effect.volume = fminf(volume, 1.0f);
    effect.samples = (unsigned int)(fminf(seconds, 2.0f) * CRUMB_AUDIO_SAMPLE_RATE);
    if (effect.samples < 2) {
        return;
    }
    write = atomic_load_explicit(&write_index, memory_order_relaxed);
    next = (write + 1) % COMMAND_SLOTS;
    if (next == atomic_load_explicit(&read_index, memory_order_acquire)) {
        return;
    }
    commands[write] = effect;
    atomic_store_explicit(&write_index, next, memory_order_release);
}

void crumb_tone(float frequency, float seconds, float volume) {
    if (isfinite(frequency) && frequency >= 20.0f && frequency <= 20000.0f) {
        submit(frequency, seconds, volume);
    }
}

void crumb_noise(float seconds, float volume) { submit(0.0f, seconds, volume); }

static int submit_sound(struct sound_command command) {
    const unsigned int write = atomic_load_explicit(&sound_write_index, memory_order_relaxed);
    const unsigned int next = (write + 1) % SOUND_COMMAND_SLOTS;

    if (!atomic_load_explicit(&enabled, memory_order_acquire) ||
        next == atomic_load_explicit(&sound_read_index, memory_order_acquire)) {
        return 0;
    }
    sound_commands[write] = command;
    if (command.kind == SOUND_PLAY) {
        /* A callback may consume the command only after its transport state is visible. */
        atomic_store_explicit(&sound_paused, 0, memory_order_release);
        atomic_store_explicit(&sound_stopped, 0, memory_order_release);
#ifdef CRUMB_AUDIO_TEST_HOOKS
        crumb_audio_test_before_sound_play_publish();
#endif
    }
    atomic_store_explicit(&sound_write_index, next, memory_order_release);
    return 1;
}

void crumb_sound_play(int handle, float volume) {
    struct sound_command command;

    if (!isfinite(volume) || volume <= 0.0f ||
        !spk_sound_lookup(handle, &command.samples, &command.sample_count) ||
        command.samples == NULL || command.sample_count == 0) {
        return;
    }
    command.kind = SOUND_PLAY;
    command.width = width(handle);
    command.position = 0;
    command.epoch = atomic_load_explicit(&sound_epoch, memory_order_acquire);
    command.volume = fminf(volume, 1.0f);
    (void)submit_sound(command);
}

void crumb_sound_pause(void) { atomic_store_explicit(&sound_paused, 1, memory_order_release); }

void crumb_sound_resume(void) { atomic_store_explicit(&sound_paused, 0, memory_order_release); }

void crumb_sound_stop(void) {
    atomic_fetch_add_explicit(&sound_epoch, 1, memory_order_acq_rel);
    atomic_store_explicit(&sound_stopped, 1, memory_order_release);
    atomic_store_explicit(&sound_position, 0, memory_order_release);
}

float crumb_sound_position(void) {
    if (!atomic_load_explicit(&enabled, memory_order_acquire) ||
        atomic_load_explicit(&sound_stopped, memory_order_acquire)) {
        return 0.0f;
    }
    return (float)atomic_load_explicit(&sound_position, memory_order_acquire) /
           (float)CRUMB_AUDIO_SAMPLE_RATE;
}

void crumb_sound_seek(float seconds) {
    struct sound_command command;
    float bounded;

    if (!isfinite(seconds)) {
        return;
    }
    bounded = fmaxf(0.0f, fminf(seconds, 180.0f));
    command.kind = SOUND_SEEK;
    command.width = 0;
    command.samples = NULL;
    command.sample_count = 0;
    command.position = (unsigned int)(bounded * CRUMB_AUDIO_SAMPLE_RATE);
    command.epoch = atomic_load_explicit(&sound_epoch, memory_order_acquire);
    command.volume = 0.0f;
    (void)submit_sound(command);
}

static void receive_sound_commands(void) {
    unsigned int read = atomic_load_explicit(&sound_read_index, memory_order_relaxed);
    const unsigned int end = atomic_load_explicit(&sound_write_index, memory_order_acquire);
    const unsigned int epoch = atomic_load_explicit(&sound_epoch, memory_order_acquire);

    while (read != end) {
        const struct sound_command command = sound_commands[read];
        if (command.epoch == epoch) {
            if (command.kind == SOUND_PLAY) {
                backing_track.samples = command.samples;
                backing_track.width = command.width;
                backing_track.sample_count = command.sample_count;
                backing_track.position = 0;
                backing_track.epoch = command.epoch;
                backing_track.volume = command.volume;
            } else if (backing_track.samples != NULL) {
                backing_track.position = command.position < backing_track.sample_count
                                             ? command.position
                                             : backing_track.sample_count;
            }
        }
        read = (read + 1) % SOUND_COMMAND_SLOTS;
        atomic_store_explicit(&sound_read_index, read, memory_order_release);
    }
}

static void receive_commands(void) {
    unsigned int read = atomic_load_explicit(&read_index, memory_order_relaxed);
    /* Snapshot bounds callback work even if the producer continues submitting. */
    const unsigned int end = atomic_load_explicit(&write_index, memory_order_acquire);

    while (read != end) {
        for (unsigned int i = 0; i < CRUMB_AUDIO_VOICES; ++i) {
            if (voices[i].position >= voices[i].effect.samples) {
                voices[i].effect = commands[read];
                voices[i].position = 0;
                voices[i].phase = 0.0f;
                noise_seed = noise_seed * UINT32_C(1664525) + UINT32_C(1013904223);
                voices[i].random = noise_seed;
                break;
            }
        }
        /* Full voice capacity drops the new effect instead of cutting a sound. */
        read = (read + 1) % COMMAND_SLOTS;
        atomic_store_explicit(&read_index, read, memory_order_release);
    }
}

static float next_sample(struct voice *voice) {
    const float tau = 6.2831853071795864769f;
    const unsigned int length = voice->effect.samples;
    const unsigned int position = voice->position++;
    const unsigned int attack = length / 2 < 96 ? length / 2 : 96;
    const float onset = fminf((float)position / (float)attack, 1.0f);
    const float decay = (float)(length - 1 - position) / (float)(length - 1);
    float wave;

    if (voice->effect.frequency == 0.0f) {
        voice->random = voice->random * UINT32_C(1664525) + UINT32_C(1013904223);
        wave = (float)(voice->random >> 8) / 8388607.5f - 1.0f;
    } else {
        wave = sinf(voice->phase);
        voice->phase += tau * voice->effect.frequency / CRUMB_AUDIO_SAMPLE_RATE;
        if (voice->phase >= tau) {
            voice->phase -= tau;
        }
    }
    /* Leave room for overlapping effects, with a short onset and percussive decay. */
    return wave * voice->effect.volume * 0.25f * onset * decay;
}

void crumb_audio_render(int16_t *samples, size_t count) {
    const int channels = crumb_audio_channels();
    if (!atomic_load_explicit(&enabled, memory_order_acquire)) {
        memset(samples, 0, count * channels * sizeof *samples);
        return;
    }
    receive_commands();
    receive_sound_commands();
    if (atomic_load_explicit(&sound_stopped, memory_order_acquire) ||
        backing_track.epoch != atomic_load_explicit(&sound_epoch, memory_order_acquire)) {
        memset(&backing_track, 0, sizeof backing_track);
    }
    if (channels == 2) {
        receive_mix();
        const bool paused = atomic_load_explicit(&sound_paused, memory_order_acquire);
        for (size_t frame = 0; frame < count; ++frame) {
            float out[2] = {0};
            if (!paused && backing_track.position < backing_track.sample_count) {
                const int16_t *pcm =
                    backing_track.samples + (size_t)backing_track.position++ * backing_track.width;
                out[0] = pcm[0] * (backing_track.volume / 32768);
                out[1] = pcm[backing_track.width - 1] * (backing_track.volume / 32768);
            }
            for (int i = 0; i < CRUMB_AUDIO_VOICES; ++i) {
                if (voices[i].position < voices[i].effect.samples) {
                    float value = next_sample(&voices[i]);
                    out[0] += value;
                    out[1] += value;
                }
            }
            for (int i = 0; i < CHANNELS + SHOTS; ++i)
                mix_player(&players[i], out);
            float volume = advance(&master);
            samples[2 * frame] = limit(out[0] * volume);
            samples[2 * frame + 1] = limit(out[1] * volume);
        }
        for (int i = 0; i < CHANNELS; ++i)
            atomic_store_explicit(&positions[i], (unsigned int)players[i].cursor,
                                  memory_order_release);
        atomic_store_explicit(&sound_position, backing_track.position, memory_order_release);
        return;
    }
    for (size_t sample = 0; sample < count; ++sample) {
        float mixed = 0.0f;
        if (!atomic_load_explicit(&sound_paused, memory_order_acquire) &&
            backing_track.position < backing_track.sample_count) {
            mixed += ((float)backing_track.samples[backing_track.position++] / 32768.0f) *
                     backing_track.volume;
        }
        for (unsigned int i = 0; i < CRUMB_AUDIO_VOICES; ++i) {
            if (voices[i].position < voices[i].effect.samples) {
                mixed += next_sample(&voices[i]);
            }
        }
        samples[sample] = (int16_t)(fmaxf(-1.0f, fminf(mixed, 1.0f)) * 32767.0f);
    }
    atomic_store_explicit(&sound_position, backing_track.position, memory_order_release);
}
