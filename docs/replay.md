# Replaying keyboard input

`speck replay <game.spk> <keys>` runs a finite series of keyboard states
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

Each nonblank line starts with a positive decimal frame count. Separate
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
