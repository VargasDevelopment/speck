# Architecture

Speck remains one Rust crate plus a small C runtime. The compiler uses `ctrlc` and `png`.
Integration tests also use `tempfile`. Generated games do not link Rust.

```text
.spk entry file and imports
  -> source map and canonical file graph
  -> lexer (tokens with source IDs and byte spans)
  -> parser (per-file AST)
  -> module name resolution and flattened program
  -> semantic/type validation and compile-time constant evaluation
  -> host-tagged textual LLVM emitter
  -> compatible llvm-as, or Clang-direct, validation and bitcode
  -> Clang native object
  -> native link with selected CRuMB presenter objects
       (LLD on Linux, Apple ld and system frameworks for Cocoa on macOS)
  -> native executable
```

`src/lib.rs` exposes the analysis and LLVM-emission pipeline. `src/main.rs` and
`src/cli.rs` are a thin command boundary. `lexer`, `parser`, and `sema` are
independent stages that return source-located diagnostics. Successful `analyze`
returns a `CheckedProgram` owning the single validated AST. Its `ast()` accessor
permits read-only inspection; private storage prevents mutation or unchecked
construction. Both public LLVM emission entry points require `&CheckedProgram`,
so parsing alone cannot bypass validation. Parser recursion and constructed
expression trees share a nesting budget, with expression parsing isolated in
`parser/expression.rs`.

`analyze_path` loads the entry file and its import closure in `modules.rs`.
The loader caches canonical file identities, rejects cycles, and reads import
headers before full parsing so qualified empty struct literals can be distinguished
from condition blocks. `modules/resolve.rs` resolves each file's own namespace and
lexical locals, then combines declarations for the existing semantic passes.
Semantic names use readable file qualifiers such as `rooms.spk::Room`; the LLVM
backend alone quotes and escapes symbols. Dependencies reached through multiple
aliases share one declaration, nominal type, and global storage.

`source.rs` owns file paths, text, and line indexes. Every `Span` includes a
`SourceId` with file-local byte offsets. Successful `CheckedProgram::sources()`
and failed `AnalysisError::sources` retain the source map and attempted dependency
paths, including missing imports, for diagnostics and editing tools. Source-string
analysis keeps its existing convenience API; file analysis is required for imports.

The LLVM backend only produces text. Tool discovery, files, subprocesses, and
linking live in `toolchain.rs`, keeping the emitter independent of LLVM's API.
`runtime_sources.rs` embeds CRuMB's source bundle and owns temporary input
directories during native compilation, so installed compilers do not depend
on their original checkout. Up to four Clang processes compile the selected
runtime sources concurrently. `CheckedProgram::asset_blobs` supplies decoded
image and sound data for a separate read-only assembly object. Each `.incbin`
symbol starts on a 16-byte boundary. Only descriptors go into LLVM IR.
A future library-based backend can therefore replace the emitter without
changing parsing or semantics.

The validated AST distinguishes `ValueType` (scalars, named structs, and fixed
arrays) from `ReturnType` (a value type or `void`). Array lengths retain their
source form until semantic analysis resolves positive literals and `i32`
constants.
Semantic analysis collects constant, global, and function names before checking
bodies. `sema/type_resolution.rs` resolves array-length constants before ordinary
constant and global-initializer evaluation, including lengths in the aggregate
types of their dependencies. Both phases use `sema/constants.rs` for scalar
operations and typed array/struct construction. Callers supply leaf-expression
lookup so binding rules and phase-specific diagnostics remain explicit.

The early resolver and ordinary constant evaluator retain separate dependency
state: the early pass works with unresolved types and caches root diagnostics,
while the later pass consumes validated declarations and skips known-invalid
constants. Evaluated scalar and aggregate values let LLVM emit native
initializers without runtime initialization.

Both phases use the demand-driven worklist in `sema/constants/dependencies.rs`.
A lookup returns a cached value or requests a dependency with its use span;
it never invokes another declaration evaluator. Each active initializer retains
its expression tasks and partial aggregate values in `constants/evaluation.rs`.
After caching a dependency, evaluation resumes at its reference without replaying
completed elements or operands. Only references actually reached by evaluation
participate in cycle detection, preserving short-circuit behavior. Expression
and declaration continuations use heap storage. Early type preparation likewise
retains its length cursor, resolves each type once, and traverses named struct
declarations with an explicit worklist.

Aggregate construction checks resolved value depth iteratively before creating
the parent. The shared evaluator admits at most 128 nested array/struct levels,
including children obtained from other declarations. This bounds later recursive
value cloning, destruction, and LLVM constant formatting independently of syntax
and import limits; constants, globals, and early length evaluation share the rule.

Struct declarations are collected before value and function checking, so type
use and literals can refer forward within the module. Compiler-only metadata
keeps field names and types in declaration order. An iterative strongly
connected component pass rejects recursive value layout, and the same graph
propagates invalid array lengths to containing types. Literal checking builds
a name-to-initializer view for duplicate, missing, and unknown diagnostics
while LLVM emission evaluates initializers in source order and inserts each
value at its declaration-order field index.

Boolean `&&` and `||` lower directly to branches and merge phi nodes. Numeric
compound assignment lowers to one target load, one right-expression evaluation,
the existing typed arithmetic instruction, and one store. `f32`-to-`i32`
conversion branches around the potentially unsafe `fptosi`: NaN, high, and low
paths produce zero or a clamp value, and only a proven in-range path executes
the conversion. User functions and all effect-only CRuMB declarations emit
actual LLVM `void`, `call void`, and `ret void` forms.

The range `for` statement has its own small AST node rather than introducing a
range expression or runtime type. Semantic analysis checks both bounds before
opening a child scope containing one read-only `i32` loop binding. LLVM
evaluates lower then upper once in the preheader, stores the current index in
an `i32` stack slot, branches on signed `icmp slt`, emits the existing block
lowering, and adds one on the back edge. No CRuMB call or iterator ABI is
involved.

Assignment targets now retain expression structure. Semantic lvalue validation
recursively walks any alternating sequence of indexed elements and struct
fields back to its root binding, carries the selected type and root mutability
forward, and rejects non-addressable expressions or any write rooted in
`const`. LLVM lowering performs the same validated path walk to produce one
pointer into nested storage. Fixed arrays lower to ordinary `[N x T]` LLVM
values and storage; local literals use `insertvalue`, globals use native
aggregate initializers, and element addresses use `getelementptr`.

Compact array literals carry a zero fill or quoted text in the AST.
`sema/array_seed.rs` checks their contextual shape and bounds expansion before
materializing constant elements. Both constant evaluators reuse that logic.
The backend emits `zeroinitializer` for a zero fill and for arrays whose
contents have all-zero bit patterns. This keeps negative floating zero distinct.
Text lowers to normal integer array values. CRuMB needs no text or font API.

Named records lower to LLVM named aggregate types such as
`%spk_struct_Platform = type { i32, i32, i32, i32 }`. Locals and globals use
that value type directly. Field lvalues use their declaration index in
`getelementptr`, and field reads from returned rvalues use `extractvalue`.
Function parameters and returns carry the aggregate by value in the generated
LLVM signature. No target size, alignment, or data layout is hard-coded; the
host-selected Clang remains authoritative.

Function-local storage, including hidden range-loop counters, is allocated in
the function entry block. Initializer stores remain at their source execution
point, preserving control-flow semantics while preventing repeated loop
iterations from growing the native stack.

Array and struct lowering is recursive rather than special-cased by aggregate
shape. An array of structs is `[N x %spk_struct_Name]`; a fixed-array field is
the same `[N x T]` value nested in the named record. Constant evaluation and
LLVM constant emission recurse through the declared element and field types,
so immutable nested level data becomes a native constant initializer. Loading
an indexed struct produces a value copy, while an assignment path retains the
address of the root storage and descends with checked array GEPs and fixed field
GEPs. No compiler or runtime reference value is introduced.

Each dynamic array access emits signed nonnegative and upper-bound comparisons.
The valid branch alone executes an `inbounds getelementptr`; the failure branch
calls `crumb_bounds_fail(index, length)` and is unreachable afterward. The
CRuMB helper is a 39-byte function in the audited Linux object plus its
diagnostic string. Link-section garbage collection removes it from programs
that never perform checked indexing.

Every runtime `i32` division similarly checks for a zero divisor and the one
signed overflow pair, `-2147483648 / -1`, before emitting `sdiv`. Invalid input
branches to `crumb_division_fail(dividend, divisor)` and is unreachable after
the call. Valid division uses the ordinary LLVM instruction. Keeping this as a
narrow failure edge avoids LLVM poison today without committing the language to
a generalized exception representation; a future exception design can replace
the edge without changing valid arithmetic or expression syntax.

`toolchain.rs` contains the deliberately small host abstraction. It recognizes
only Linux x86-64 and macOS ARM64, and owns the object/executable suffixes,
runtime platform source, compiler flags, and link strategy that differ between
them. Unsupported hosts receive a diagnostic; this is native compilation, not
cross-compilation.

On macOS, Clang and the SDK are discovered with `xcrun` before PATH and an
already installed Homebrew LLVM are considered. On Linux, Clang, `llvm-as`, and
`ld.lld` are discovered on PATH. The selected Clang's `-dumpmachine` result is
validated against the Rust-detected host and written into the textual module as
its LLVM target triple. Speck intentionally omits a hand-maintained target data
layout: the selected Clang supplies the authoritative layout when it consumes
the module. A discovered `llvm-as` is used only when its bitcode can also be
consumed by that Clang; otherwise Clang validates and compiles the `.ll` file
directly. In either case, both `.ll` and `.bc` remain in `build/`.

CRuMB's `crumb.h` is the stable C ABI boundary. The generated object exports
`spk_start`, `spk_update(float)`, and `spk_draw`; CRuMB supplies `main`, owns the
loop, and exposes initialization, frame delta, debug output, software drawing,
digital-key queries, orderly quit requests, and shutdown. A normal headless
build executes five deterministic 1/60-second frames without wall-clock pacing
or host input. Browser development and native Cocoa builds are paced and
unbounded by default, with the same private finite override for tests.

The public ABI also contains deliberately narrow array-bounds and integer-
division failure hooks. They report the invalid operands to standard error and
terminate; they do not introduce an exception, allocator, generalized panic
object, or runtime metadata.

`runtime/crumb/keys.def` is the canonical keyboard catalog, including stable IDs,
public names, browser codes, native codes, and sided modifier masks. C consumes
it directly for enums and native mapping; a dependency-free Cargo build script
validates the catalog and derives Rust metadata and the viewer's allowlist.
Compiler constants iterate that metadata. The catalog is embedded with the
runtime sources, so installed compilers do not depend on a checkout. Editor
highlighting recognizes the `KEY_*` naming convention instead of maintaining
another key inventory. Old IDs remain stable; new keys append to the catalog.

CRuMB's graphics path is split by responsibility:

- `framebuffer.c` owns a packed, row-major RGB framebuffer with per-game dimensions (320x180 by default) and implements
  clear and clipped rectangle rasterization, including per-channel integer alpha blending.
  Shader programs route these same operations into the ordered screen draw stream.
- `gfx.h` defines the descriptor tables, capture slices, draw calls and pad queries.
  `gfx_cpu.c` clips pixel centers, distributes scanlines among the caller and up to
  seven workers, and samples premultiplied RGBA8 assets or persistent RGBA16F targets.
  Target writes are staged until the draw finishes so feedback can discard the whole draw.
- On macOS `gfx_metal.m` compiles the embedded Metal source at startup and builds
  the blend and pixel format variants. Consecutive draws to one texture share
  a render pass. Three command buffers can be in flight. Each has a shared
  arena for parameters and global snapshots. Unchanged slices reuse the previous
  snapshot for that shader. The compiler's feedback guard rejects self-sampling
  and routes unresolved target reads through the CPU with synchronized textures.
  `SCREEN` uses RGBA8. Reading a pixel or capturing a frame waits for the GPU.
  `SPECK_GPU=0` selects CPU rendering. `SPECK_GPU_TIMING=1` logs GPU milliseconds
  per command buffer.
- `input.c` owns fixed current, pressed, and released bytes for the shared keyboard catalog's
  key identifiers, mouse coordinates and button transitions, cursor preference,
  pad state and the runtime quit flag. It allocates nothing,
  bounds-checks every public query, and can be manipulated directly by tests.
- `present_ppm.c` is selected for normal builds. After every `spk_draw`, it
  overwrites `build/frame.ppm` with a dependency-free binary P6 PPM image.
  A separately compiled replay variant adds scripted input and writes only
  the final frame.
- `present_stream.c` is selected only by `speck dev`. It connects to a loopback
  TCP listener created by the development host, sends length-checked,
  sequence-numbered complete RGB frames, and receives separate fixed-size input
  records over the reverse direction of that socket.
- `present_cocoa.m` is selected by `speck run` and `speck build --native` on macOS ARM64. It owns the
  AppKit window, keyboard and mouse input, event pumping, focus-loss release,
  Metal or CoreGraphics presentation, backing-pixel scaling, and window-close
  request.
- `crumb.c` owns lifecycle sequencing and calls four private presenter hooks:
  initialize, poll, present, and shut down. Poll and present report continue,
  clean stop, or error. CRuMB knows neither platform event values nor the
  selected presenter's implementation.
- `platform/posix_main.c` supplies the program entry point and the private
  SIGINT request flag used by both supported hosts. The signal handler performs
  no work beyond setting `sig_atomic_t`; `crumb.c` observes it between frames,
  shuts down the selected presenter, and restores the previous handler.

The public C ABI provides compile-time per-game framebuffer dimensions and pixel access, the
typed functions emitted by Speck, and the input and quit functions. Stable key
numbers live only in CRuMB's private header and the compiler's predefined
constants. Browser codes, HTTP, TCP, AppKit, `NSEvent`, and macOS hardware codes
are absent from the public header and Speck semantics. Every presenter consumes
the same framebuffer and produces the same portable input state, so a future
contest presenter can replace PPM, stream, or Cocoa without changing Speck
programs, drawing operations, or the rasterizer.

The interactive frame lifecycle is deliberately explicit:

1. Clear the previous frame's `pressed` and `released` flags.
2. Call the selected presenter's poll hook and apply all pending
   transitions.
3. Run `spk_update(dt)` and `spk_draw` while input state remains stable.
4. Present the completed framebuffer.
5. Stop after that completed frame if Speck called `quit()`, or before another
   update when close, disconnect, or SIGINT was observed.

When a key or mouse button goes down and up during step 2, `pressed`
is true for that frame while `down` is false. Keys also report `released`.
Repeated events that leave held state unchanged set no transition flag.
The ordinary PPM poll hook is a no-op, preserving deterministic five-frame output.

## Headless replay

`src/cli/replay.rs` validates [input tapes](replay.md) before building. It passes a
private native-endian stream on stdin with the frame count, controller presence,
save seeds and runs. A run holds the duration, complete keyboard state, button
masks for the controller and mouse, six pad axes, two mouse coordinates and
a screenshot flag. `present_ppm.c` seeds isolated storage
before `spk_start` and applies each run through the shared input state. Replay
uses the same renderer offscreen, without pacing. It reads back only requested
frames and the final frame. Rust encodes named PNG shots from scratch files
after a successful run. Optional audio capture renders 800 frames per update.

## Native Cocoa presenter

`speck run game.spk` selects Cocoa only for a native macOS ARM64 host and emits
separately named `_native` IR, bitcode, objects, and executable artifacts.
`speck build game.spk --native` selects the same presenter with plain code
generation and returns without starting the game. The Cocoa window reuses the
compiler's zero-terminated `spk_game_title` bytes. Storage hashes the full
title using its explicit byte length. The
toolchain compiles `present_cocoa.m` explicitly as Objective-C and links AppKit
and CoreGraphics along with AudioToolbox for that variant. Only macOS
shader builds link Metal. Cocoa games using controller calls also link
GameController and CoreHaptics. `present_pad.m` polls the first extended
gamepad, tracks disconnects, flips stick Y and drives separate handle
actuators where supported.

The titled, resizable window uses a first-responder `NSView`. The default
size is 960×540 points. Larger games fit within 80% of the visible screen.
F11 or Control-Command-F toggles full screen. By default the cursor hides over
focused full-screen content. Games can override this with `show_cursor`.
The view restores the cursor when the pointer leaves the content area,
the window loses focus or the game exits.

A `CAMetalLayer` displays the screen texture at backing resolution using a
linear sampler, with black bars to preserve aspect ratio. The CPU fallback uses CoreGraphics with high interpolation
quality for shaders. Games without shaders keep integer nearest-neighbor
scaling when possible and fractional downscaling otherwise. AppKit events
are drained by the pre-update poll hook on the main thread. `keyDown:` and
`keyUp:` translate physical codes through the shared catalog; AppKit repeat
events are ignored. `flagsChanged:` uses device-specific modifier masks to keep
left and right Shift, Control, Alt, and Meta independent.

Mouse button events latch presses during the poll. The view ignores
activation clicks. Each focused poll converts the pointer to backing
pixels, removes the letterbox offset, flips AppKit’s Y axis and divides
by the display scale.
`windowDidResignKey:` releases all held keys and mouse buttons.
Escape reaches the game normally. `windowWillClose` releases held input
and returns a clean stop to the frame loop.

On macOS 14 and newer a view display link requests 60 Hz, including on
120 Hz displays. The event pump waits for the next tick before updating.
It continues processing events while minimized and suspends game updates
until restored. Focus loss also clears controller state. A timeout
keeps covered windows responsive if callbacks stop. Older systems use a
timed event wait. The browser presenter uses monotonic deadlines. Both
presenters pass a fixed `1/60` delta to game code.

## Native audio

The public `crumb_tone` and `crumb_noise` functions lower from table-defined
Speck builtins. Cocoa builds compile `audio.c` and `audio_macos.c`, linking the
system AudioToolbox framework. PPM and stream builds instead compile
`audio_null.c`; remote browser development never opens a device on the game
host. Audio is a separate runtime subsystem, not part of the Cocoa window.

`audio.c` validates requests and sends immutable commands through a fixed
32-entry single-producer/single-consumer queue with lock-free C11 atomics.
The callback owns eight procedural voices and renders 48 kHz PCM16.
Stereo assets or new mixer calls select interleaved stereo. The mixer
also has 32 pitched one-shot voices and 16 independent channels. CRuMB
publishes channel commands together after startup and after each draw.
Sine tones and deterministic pseudo-random noise use a short attack and decay;
mixing reserves per-voice headroom and clamps the final sum. Rendering performs
no allocation, locking, logging, or calls into Speck. Tests exercise synthesis
without audio hardware, including concurrent submission and numerical extremes.

Top-level `sound NAME = "path.wav"` declarations are resolved relative to their
declaring module. The loader validates a 32 MiB/180 second subset of RIFF/WAVE
(48 kHz, mono or stereo, PCM16), records both the requested path and canonical symlink
target as dependencies, and assigns handles by sorted resolved declaration name.
It retains PCM bytes in the linked asset object. LLVM emission generates
`spk_sound_lookup`, so the runtime executable has no asset
file I/O or dependency on the source tree.

`audio.c` owns a second fixed single-producer/single-consumer queue for play and
seek commands. The callback alone owns the active backing-track pointer, length,
volume, and sample position. Pause and stop use lock-free atomic state outside
that bounded queue; a stop epoch invalidates already queued transport commands.
The callback mixes one PCM track with procedural voices and publishes its sample
position atomically. It performs no allocation, file I/O, locking, or logging.
The null backend implements silent no-ops and reports position zero.

`audio_macos.c` opens the default output AudioUnit. The device asks for as many
frames as it needs and the callback renders exactly those. An earlier version kept
three 256-frame buffers queued; devices that take more than 768 frames at once,
such as Bluetooth headphones, emptied it and clicked. The unit follows the user's
default device. Before it starts, CRuMB asks the system to read every embedded
sound, so the audio thread does not wait for the disk. Audio starts before
`spk_start`; an initialization failure cleans up and prints one warning without
failing the game. All normal exits synchronously stop and dispose the unit before
resetting mixer storage.

## Development browser presenter

`speck dev` is a host-side orchestration mode, not a different language. It
builds a separately named `_dev` native executable whose CRuMB objects contain
the stream presenter instead of the PPM presenter. The compiler process creates
two listeners:

```text
native Speck `_dev` process
  <-> private loopback TCP frame/control protocol
  <-> Rust development host (validates and retains latest complete frame)
  <-> localhost HTTP long polling and bounded input POSTs
  <-> generic HTML canvas viewer
```

The binary frame/control channel and inherited game stdout/stderr are separate,
so debug logs cannot corrupt framing. Game-to-host frame bytes are unchanged.
Host-to-game controls use an 8-byte `SPKI` record described in the viewer
documentation. The server retains only the latest complete frame. A slow
browser may skip frames, but it cannot observe a partial frame. HTTP long
polling and narrow input POSTs avoid adding a WebSocket framework. The viewer
disables smoothing and chooses integer scaling whenever the viewport can fit at
least one native-size framebuffer.

One browser client owns input at a time. A 250 ms heartbeat renews a one-second
host lease; explicit blur/hide/page-exit release messages and lease expiry both
send `release-all`. This supplies deterministic disconnect behavior despite
the viewer's stateless HTTP requests. Unsupported keys are ignored, client IDs
and message shapes are validated, request bodies are capped at 128 bytes, and
ordinary browser control requests are serialized to preserve transition order.

The normal build path selects only `present_ppm.c`; it does not compile or link
the TCP presenter. The HTML, HTTP server, Ctrl-C handler, and orchestration code
live in the Speck compiler executable, which is already a development-time
tool. They do not appear in a generated normal game executable.

## Current limitations

- Native host support is limited to Linux x86-64 and macOS ARM64.
- Output is dynamically linked against host system libraries and, for Cocoa,
  Apple system frameworks.
- CRuMB uses `printf` solely for development verification.
- Keyboard input is physical digital input from the shared catalog. There is
  no text or lock-key/Fn API. Platform-reserved shortcuts
  may be intercepted before reaching the game.
- Native window presentation is macOS ARM64-only. Linux retains PPM and browser
  development presentation and never attempts to compile Objective-C.
- The browser transport keeps only the newest frame and has no compression,
  authentication, TLS, persistent browser connection, or hot reload. Its HTTP listener is
  loopback-only unless the developer explicitly selects another bind address.
- Global initialization is deliberately compile-time-only; local constants and
  general compile-time execution do not exist.
- Range loops support only an exclusive `i32` upper bound and unit positive
  stepping. There are no range values or array iterators.
- Constant evaluation diagnoses integer overflow and division by zero. Runtime
  integer overflow and division-by-zero behavior remain provisional.
- The backend emits straightforward stack-based IR and relies on Clang's LLVM
  optimizer; it is inspectable rather than size-optimal.

Persistent integer storage lives in `runtime/crumb/storage.c`. Generated
`spk_start` initializes its namespace from a private UTF-8 game-title constant
before user code. The language registry owns the two typed save/load calls;
normal runtime materialization bundles the implementation and header. Storage
is synchronous on the game thread, uses separate versioned slot files, and
replaces one slot atomically. The audio callback never touches storage.
