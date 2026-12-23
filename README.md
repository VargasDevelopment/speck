# Speck

**Speck — a tiny language for tiny games.**

Speck is a deliberately small compiled language for native games and visual
experiments. Small binaries remain a design value; fitting a complete game
distribution on a 1.44 MB floppy disk is an optional challenge. Speck source is
checked and lowered to readable textual LLVM IR, compiled to native object
code, and linked with CRuMB.

**CRuMB — Compact Runtime for ultra-Minimal Binaries.**

CRuMB is Speck's narrow C ABI platform layer. It owns startup, the frame loop,
the frame delta, a configurable RGB software framebuffer (320x180 by default), portable input
state, debug output, and shutdown. Its normal headless build runs five
deterministic input-free frames and writes a PPM. A development-only presenter
can instead stream complete frames and receive keyboard transitions through the
Speck compiler's small browser server. On macOS ARM64, a native Cocoa presenter
displays the same framebuffer and supports keyboard, mouse and controller
input in a resizable window. CRuMB remains independent of SDL, Raylib, GLFW,
and other game frameworks.

LLVM and the Speck compiler are development-time tools. They are not intended
to ship with a compiled game; the build output is a native executable linked
with CRuMB.

## Play Hellbender

[Hellbender](games/hellbender/README.md) is Speck’s official showcase game. Swim around the river spirits and cross your wake to catch them.
Speck draws the artwork, plays the music and runs every mechanic.

[![Hellbender at the moonlit river](games/hellbender/docs/title.png)](games/hellbender/README.md)

```sh
# Apple silicon Mac, with audio
cargo run -- run games/hellbender/hellbender.spk

# Browser development viewer on either supported host
cargo run -- dev games/hellbender/hellbender.spk

# Play the first rescue headlessly and inspect build/frame.ppm
cargo run -- replay games/hellbender/hellbender.spk games/hellbender/tests/first-light.keys
```

Press Enter to dive. Swim with WASD or the arrows and dash with Space.
H opens the field guide from the title.

## Quick start

The current slice supports native builds on Linux x86-64 and macOS ARM64. It
requires Rust/Cargo and Clang. Linux also requires LLD. A standalone `llvm-as`
is optional because Clang can validate and compile textual LLVM IR directly.

```sh
cargo test --all-targets

# Check source without Clang, LLVM tools, or build artifacts
cargo run -- check examples/crumb_bum.spk

cargo run -- build examples/crumb_bum.spk
./build/crumb_bum

# Language-ergonomics example: constants, conversions, void, &&/||, and +=
cargo run -- build examples/delta_rectangle.spk
./build/delta_rectangle

# Fixed native arrays with checked indexing
cargo run -- build examples/array_values.spk
./build/array_values

# Fixed-layout struct values passed and returned by value
cargo run -- build examples/platform_value.spk
./build/platform_value

# Allocation-free level data traversed by an exclusive range loop
cargo run -- build examples/platform_array.spk
./build/platform_array

# Infrastructure-only framebuffer verification
cargo run -- build examples/framebuffer_rect.spk
./build/framebuffer_rect

# Development-only live viewer (unbounded; `quit()` or Ctrl-C stops it)
cargo run -- dev examples/moving_rectangle.spk

# Presenter-independent keyboard smoke test in the browser viewer
cargo run -- dev examples/keyboard_rectangle.spk --port 0

# Native macOS window (runs until the window closes or Ctrl-C)
cargo run -- run examples/moving_rectangle.spk

# The language-ergonomics sketch in the same native presenter
cargo run -- run examples/delta_rectangle.spk

# Keyboard input through the same Speck source and CRuMB state
cargo run -- run examples/keyboard_rectangle.spk

# Bounded native run for smoke tests
cargo run -- run examples/moving_rectangle.spk --frames 3

# macOS native-binary inspection
file build/moving_rectangle_native
otool -L build/moving_rectangle_native
```

The bounded compiler/runtime reliability audit, its deterministic regression
strategy, confirmed findings, and remaining policy questions are recorded in
[`docs/reliability.md`](docs/reliability.md).

`speck check <game.spk>` checks syntax and semantics with the same source
analysis and diagnostics used by compilation. It exits successfully for valid
source and reports errors for invalid source without discovering native tools,
emitting LLVM IR, or creating build artifacts. An installed `speck` binary needs
no Clang or linker for this command.

The build command writes host-tagged, inspectable LLVM IR to
`build/crumb_bum.ll`, validates it with a compatible `llvm-as` when available
or with Clang otherwise, compiles it with Clang, and links it with
`runtime/crumb`. It reports the detected host, tools, validation path, and
executable byte size when complete.

The compiler embeds the CRuMB source bundle and materializes private temporary
build inputs when compiling a game. A copied or installed `speck` binary can
build games after its original checkout is moved or removed; the host Clang
and linker requirements still apply. Runtime source edits take effect after
rebuilding the compiler.

`speck build game.spk --native` produces a standalone `build/game_native`
windowed executable on macOS ARM64 without launching it or embedding development
source paths. The window uses the game title. `speck run` uses the same output
name and rebuilds with diagnostics before launching.

[`speck replay`](docs/replay.md) captures the last frame of a keyboard,
mouse or controller script.
Add `--video PATH` to record every frame and `--audio PATH` to render synchronized
mono audio through CRuMB. Replay builds use fresh temporary saves, independently
of player records.

The framebuffer example writes the final headless frame to `build/frame.ppm`.
The original moving-rectangle example verifies browser and native presentation.
`delta_rectangle.spk` expresses the same kind of sketch with named constants,
`f32` simulation state, explicit pixel conversion, effect-only helper
functions, short-circuit conditions, and compound assignment. These are
small verification sketches.

`keyboard_rectangle.spk` is an infrastructure-only input smoke test. A/D or
the arrow keys move its rectangle, Space toggles its color once per physical
press, and Escape calls Speck's orderly `quit()`. The example deliberately
contains no reusable movement, physics, Pong, platforming, or BOOTS mechanics;
game behavior remains user-authored Speck code.

`speck dev` builds a separate `_dev` executable, starts its full-duplex native
frame/control stream and a local HTTP viewer, and prints the exact viewer URL.
It runs without a frame limit by default and binds only to `127.0.0.1` unless
`--bind` is supplied explicitly. Add `--watch` to rebuild and restart on source or
import edits while keeping the same browser URL. `--frames N` keeps automation bounded. See the
[development viewer guide](docs/development-viewer.md) for remote access over
an SSH tunnel, frame limits, and the transport protocol.

`speck run` is currently available only on macOS ARM64. It builds a separately
named `_native` executable and launches a normal AppKit window over the game’s
RGB framebuffer. The window uses nearest-neighbor drawing, prefers
integer backing-pixel scale factors, and centers or letterboxes the image while
resizing. Interactive runs are unbounded; closing the window or pressing Ctrl-C
requests an orderly shutdown. `--frames N` supplies the finite private runtime
limit used by automation. It does not change Speck language semantics.

Speck exposes `key_down(key: i32) -> bool`, `key_pressed(key: i32) -> bool`,
`key_released(key: i32) -> bool`, and `quit() -> void`. Predefined immutable
constants cover the ordinary physical keyboard (see the [keyboard reference](docs/language.md#digital-keyboard-input-and-shutdown)).
Games select their bindings using these names; AppKit key codes, browser `KeyboardEvent.code`,
HTTP, TCP, and presenter events remain below the Speck/CRuMB boundary.

Try `speck run examples/mouse.spk` on macOS to aim a crosshair and click
to place a marker. [Mouse input](docs/language.md#mouse-input) includes
`mouse_x()`, `mouse_y()`, `mouse_down(button)`, `mouse_pressed(button)`
and `show_cursor(visible)`. Native games and replay also support
[controllers](docs/language.md#controllers).

`tone(frequency, seconds, volume)` and `noise(seconds, volume)` provide short
procedural effects in native macOS runs. PPM and browser development stay
silent. Try `speck run examples/audio_feedback.spk` and press W, A, or D.
Bounded `sound TRACK = "track.wav"` declarations embed mono 48 kHz PCM16 WAV
tracks for native playback, including pause, resume, stop, position, and seek.
Asset paths are relative to their declaring file and participate in `--watch`.

`load_i32(slot, fallback)` and `save_i32(slot, value)` provide 16 persistent
integer slots per game title. Writes replace individual records atomically;
missing or unavailable storage uses the supplied fallback instead of failing
the game. See [the storage contract](docs/language.md#persistent-integer-slots).

A lightweight [VS Code / Cursor extension](editors/vscode/README.md) adds
syntax highlighting and basic editing for `.spk` files.

## Current limits

This is an honest small compiler/runtime slice, not a general-purpose language
or a finished tiny-game platform. There is no heap, garbage collector,
dynamic arrays, slices, or a general sprite/asset pipeline. Relative file imports provide modules
with qualified names; there is no package manager. Fixed-size explicitly typed
arrays use native value storage and checked `i32` indexing. Named structs are
fixed-layout values with no object runtime; the two aggregate forms compose
recursively for allocation-free level data. A narrow `for i in lower..upper`
statement provides exclusive, unit-step `i32` iteration without range objects
or iterator protocols. Physical keyboard input covers letters, digits, punctuation, navigation,
function keys, keypad keys, and sided modifiers. Games choose their bindings
using `KEY_*` constants. There is no text-entry API. The software
framebuffer supports clearing, opaque rectangles and alpha-blended rectangles.
Quoted character data and zero-filled buffers use [fixed arrays](docs/language.md#compact-array-literals). The Cocoa presenter is a
minimal macOS display/input path, and the browser viewer remains remote
development tooling rather than game semantics. Numeric types do not convert implicitly;
`i32(...)` and `f32(...)` make conversions explicit. Top-level immutable
constants and mutable globals use compile-time expressions, while native
executables use the host's dynamic system libraries.

See [the language reference](docs/language.md),
[design principles](docs/design-principles.md),
[language friction log](docs/friction-log.md),
[architecture](docs/architecture.md), [byte budget](docs/byte-budget.md), and
[roadmap](docs/roadmap.md).

## Contributing

Contributions are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) for the
development checks and project guidelines.

## License

Speck is available under the [MIT License](LICENSE).

Development `dev`, `replay` and native `run` builds identify bounds, integer division,
and remainder failures with the original Speck file, line, and column, including
imported modules. Locations name the failing indexed or arithmetic expression
(or assignment target for compound arithmetic). Ordinary `build` output omits
source paths and location reporting.
