# Replaying keyboard, mouse and controller input

`speck replay <game.spk> <keys>` runs a finite series of input states
through a game and saves the last frame to `build/frame.ppm`. This works on
both supported hosts without a window, browser, audio device or wall-clock
pacing. The game still receives a fixed 1/60 second delta and runs every
`update` and `draw`. Standard output and diagnostics reach the terminal.

For example, this script starts a dive and swims a rectangle.

```text
# Count followed by every key held for these frames
1 KEY_ENTER
24 KEY_UP
48 KEY_RIGHT
48 KEY_DOWN
48 KEY_LEFT
24 KEY_UP
32
```

```sh
cargo run -- replay games/hellbender/hellbender.spk games/hellbender/tests/first-light.keys
```

Each input row starts with a positive decimal frame count. Separate
[key names](language.md#digital-keyboard-input-and-shutdown) with whitespace.
Use `#` for comments. A count alone releases all keys. The script can cover
up to 216,000 frames, one hour of simulation. The compiler validates the
whole script before building. Empty scripts, invalid counts and unknown keys
produce a diagnostic.

All keys begin released. The first frame of a row applies its entire held set before
the game's update. For example, `5 KEY_W` followed by `1 KEY_W KEY_SPACE`
keeps W down for six frames, presses W once, and presses Space on frame six.
A new press needs at least one frame with that key up. Two transitions of
the same key inside one frame cannot be expressed.

## Mouse

```text
1 MOUSE_X=120.5 MOUSE_Y=64 MOUSE_LEFT
3 MOUSE_X=132 MOUSE_LEFT KEY_W
1
```

The first row presses the left button at (120.5, 64). The next three
frames hold it at (132, 64) alongside W. The last frame releases both
and keeps the pointer at (132, 64).

`MOUSE_X` and `MOUSE_Y` take finite `f32` values in [game screen
coordinates](language.md#mouse-input), including positions outside the
image. Each starts at zero and keeps its last value when omitted.
List every held button on each row using `MOUSE_LEFT`, `MOUSE_RIGHT`
and `MOUSE_MIDDLE`. As with keys, a one-frame click is a row of one
frame followed by a row without the button. Mouse fields do not connect
a controller.

## Saves, controllers and screenshots

```text
save 0 42
10
shot dash
30 KEY_W PAD_A PAD_LX=0.8 PAD_LY=-0.25
shot idle
1
```

Here, slot 0 contains 42 when `start` runs. Use `save SLOT VALUE` before
the first input row. Slots run from 0 through 15 and values are signed
32-bit integers. The last value for each slot wins.

Any pad column connects one simulated controller for the whole tape.
Button names are `PAD_A`, `PAD_B`, `PAD_X`, `PAD_Y`, `PAD_L1`, `PAD_R1`,
`PAD_L2`, `PAD_R2`, `PAD_UP`, `PAD_DOWN`, `PAD_LEFT`, `PAD_RIGHT`,
`PAD_START`, `PAD_SELECT`, `PAD_L3` and `PAD_R3`. Assign values from
−1 through 1 to `PAD_LX`, `PAD_LY`, `PAD_RX`, `PAD_RY`, `PAD_LT` and
`PAD_RT`. Positive Y points down. Each row releases omitted buttons and
resets omitted axes to zero. Rumble has no effect during replay.

`shot NAME` captures the first frame of the next row. This example writes
frames 11 and 41 to `build/shots/dash.png` and `build/shots/idle.png`.
Use up to 240 ASCII letters, digits, underscores or hyphens for the name.
The driver publishes only shots reached before the game stops.

Shader programs render offscreen with Metal on macOS. Set `SPECK_GPU=0`
to use the threaded CPU renderer available on both hosts. Small rounding
differences between renderers are possible.

Each invocation starts with a fresh private save directory, even when
`SPECK_SAVE_DIR` is set. Saves can be read back during the replay. The driver
removes the directory on return. `quit()` ends the replay after capturing the
frame that requested it. A successful replay replaces the previous image.
If the game ends before drawing a frame or the run fails, the command reports
an error and keeps any earlier image.

Replay builds have a separate `_replay` suffix and development diagnostics.
The executable consumes a private host-format stream prepared by the driver.
Use the text file for sharing. The ordinary five-frame `speck build` path
stays input-free. Fixed stepping and input make local runs repeatable, though
host math functions can round differently across platforms.

## Capturing footage with sound

Add `--video PATH` or `--audio PATH`, or both, to stream every replayed
frame to raw files that ffmpeg can read. The game writes each frame as it
runs. A FIFO works as well as a regular file. Relative paths resolve
from the directory where you run `speck`. Choose separate output paths.
Existing files at those paths will be overwritten. Without either option, replay
behaves as described above.

| Stream  | Format per frame                                                    | ffmpeg input options                                 |
| ------- | ------------------------------------------------------------------- | ---------------------------------------------------- |
| `video` | Packed top-down RGB8, `width × height × 3` bytes                    | `-f rawvideo -pix_fmt rgb24 -s WxH -r 60`            |
| `audio` | 800 little-endian signed 16-bit mono samples at 48 kHz (1600 bytes) | `-f s16le -ar 48000 -ac 1`                           |
| `audio` (stereo) | 800 interleaved left/right PCM16 pairs at 48 kHz (3200 bytes) | `-f s16le -ar 48000 -ac 2` |

A stereo sound or a call to `play`, `channel_*` or `master_volume` selects
stereo. The replay summary reports the format. Use the matching `-ac`
value when encoding.

Frame _n_ of the video matches frame _n_ of the audio. The final video
frame is also the one saved to `build/frame.ppm`. On success the command
prints each path and the game's resolution. The audio comes from the CRuMB
mixer that `speck run` uses for tones, noise and embedded sounds. With
`--audio`, `sound_position()` advances as it does in a native run. Without
it, the mixer stays off and audio calls are silent, as in `speck build`.

For a short clip, capture to files and encode them together.

```sh
speck replay games/hellbender/hellbender.spk games/hellbender/tests/first-light.keys \
  --video clip.rgb --audio clip.pcm
ffmpeg -f rawvideo -pix_fmt rgb24 -s 480x270 -r 60 -i clip.rgb \
  -f s16le -ar 48000 -ac 1 -i clip.pcm \
  -c:v libx264 -pix_fmt yuv420p -c:a aac -shortest clip.mp4
```

Raw video uses about 23 MB per second at 480×270. Mono audio uses about 5.8 MB per
minute and stereo uses twice that. For a long capture, stream the video through a FIFO into ffmpeg. Write
the audio to a regular file, then add it in a quick remux.

```sh
mkfifo video.fifo
ffmpeg -f rawvideo -pix_fmt rgb24 -s 480x270 -r 60 -i video.fifo \
  -c:v libx264 -pix_fmt yuv420p video.mp4 &
speck replay game.spk run.keys --video video.fifo --audio run.pcm
wait
ffmpeg -i video.mp4 -f s16le -ar 48000 -ac 1 -i run.pcm \
  -c:v copy -c:a aac -shortest run.mp4
```

Do not give one ffmpeg process two FIFOs. ffmpeg reads from its first input
before it opens the second, while the game opens both outputs before its
first frame, so neither side can continue. Opening a FIFO waits for its
reader. If the reader exits early, the replay fails. A failed replay leaves
its captures incomplete.
