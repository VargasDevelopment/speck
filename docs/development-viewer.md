# Development browser viewer

The browser viewer displays a native CRuMB framebuffer from a headless host. It
is a replaceable development presenter, not Speck's graphics system and not a
browser build of the game.

## Anfibio and Mac workflow

On Anfibio, from the Speck repository:

```sh
cargo run -- dev examples/keyboard_rectangle.spk --port 0
```

The command builds and launches a native `_dev` executable, starts the viewer
server, and prints lines like:

```text
Viewer URL: http://127.0.0.1:8787/
Remote access: ssh -L 8787:localhost:8787 <anfibio-host>
Then open: http://localhost:8787/
```

On the Mac, keep this tunnel open:

```sh
ssh -L 8787:localhost:8787 <anfibio-host>
```

Then open `http://localhost:8787/` in a browser. The server binds only to
Anfibio's loopback interface by default, so the tunnel is the intended remote
access path. If port 8787 is already occupied and `--port` was not specified,
Speck selects a safe ephemeral port and prints it. Use that printed port on both
sides of the SSH forwarding command.

Development mode is unbounded by default. A Speck call to `quit()`, Ctrl-C,
game failure, or host shutdown stops the child and server together. Set an
explicit limit for deterministic automation:

```sh
cargo run -- dev examples/keyboard_rectangle.spk --port 0 --frames 120
```

The frame limit is a maximum. Calling `quit()` before reaching it is successful,
including a call from `start` before any frames are streamed.

Ctrl-C is forwarded as SIGINT so CRuMB performs its normal shutdown, then the
HTTP, input-watchdog, and frame-receiver threads stop. A two-second deadline
prevents an unresponsive child from becoming an orphan. Normal game completion
or a game crash stops the server; a nonzero game status is reported. Debug
output continues to use the game's stdout/stderr and never shares the binary
frame/control channel.

A running game has no frame-arrival deadline: while it is paused in a debugger,
suspended, or starved of CPU, the viewer keeps its latest frame and resumes when
frames do. Ending the game process ends its stream; a partial final frame is
reported as truncated. After the game exits, a frame connection that stays open
is abandoned with an error after about two seconds.

## Rebuild on save

```sh
speck dev game.spk --watch --port 8787
```

Watch mode keeps the same viewer URL and SSH tunnel while restarting the whole
game after a save. It polls the contents of the root and imported source files,
including missing imports, and waits briefly for saves to settle. Removing an
import removes that file from the watched dependency set after a successful check.

An edit stops the previous game before compilation. Invalid source leaves the
viewer open with a build-failed message and prints file diagnostics in the terminal;
fixing the source or creating a missing import restarts automatically. An initially
missing or invalid root file is also recoverable. Saves during a native build are
checked again before launch, so an outdated build does not replace newer edits.

Game state and held input reset on each restart. A call to `quit()`, runtime failure,
or `--frames N` completion leaves the watcher waiting for another edit; the frame
limit applies to each run. Ctrl-C stops the watcher and its game or active native
build, including compiler subprocesses. This is whole-game restart, without state
preservation or incremental compilation.

## Deliberate non-local binding

When both machines are on the same tailnet, the SSH tunnel remains the most
isolated option and can use Anfibio's MagicDNS name:

```sh
ssh -L 8787:localhost:8787 anfibio
```

Alternatively, expose the viewer directly to permitted tailnet peers by
binding specifically to Anfibio's Tailscale IPv4 address:

```sh
cargo run -- dev examples/moving_rectangle.spk --bind "$(tailscale ip -4)" --port 8787
```

Then open `http://<anfibio-tailscale-ip>:8787/` from the Mac. Tailscale encrypts
the tailnet connection and enforces the tailnet's grants or ACLs, but the Speck
viewer itself still has no application-level authentication or TLS. The command
therefore prints a warning for every non-loopback bind; bind to the specific
Tailscale address rather than `0.0.0.0` or an untrusted interface. An explicitly
requested occupied port produces an error instead of silently choosing a
different one.

## Presentation selection

CRuMB calls a private four-function presentation boundary: presenter
initialization, nonblocking event polling before `spk_update`, frame
presentation after `spk_draw`, and presenter shutdown.

- `speck build` compiles and links the PPM presenter. It preserves the fixed
  five-frame deterministic loop and writes `build/frame.ppm`.
- `speck dev` produces separately named `_dev` artifacts and links the loopback
  stream presenter. Its paced loop is unbounded unless `--frames N` sets the
  private `SPECK_FRAME_LIMIT` override.
- `speck run` produces separately named `_native` artifacts on macOS ARM64 and
  links the Cocoa presenter. It runs without a frame limit by default; the CLI's
  `--frames` option supplies a bounded test override.

Procedural effects and embedded `sound` tracks play only in native macOS
`speck run`. PPM builds and browser development accept the same calls silently,
return zero for `sound_position()`, and do not open an audio device on the game
host. WAV files still participate in `--watch`; browser audio transport is not
implemented.

Neither selection changes the Speck source, framebuffer drawing operations, or
portable input semantics. The transport environment variables are a private
contract between the development command and its development runtime.

## Native frame protocol

The `_dev` process connects to a compiler-owned TCP listener on `127.0.0.1`.
Loopback TCP was chosen because it is reliable, ordered, dependency-free in C,
and portable across the supported Linux and macOS POSIX hosts. The listener
uses an ephemeral private port and is never exposed to the browser or network.

Every frame is a 24-byte big-endian header followed immediately by one complete
raw RGB payload:

| Offset | Bytes | Field | Required value |
| ---: | ---: | --- | --- |
| 0 | 4 | Magic | ASCII `SPKF` |
| 4 | 1 | Version | `1` |
| 5 | 1 | Pixel format | `1` (`RGB8`) |
| 6 | 2 | Header length | `24` |
| 8 | 2 | Width | Game width, `1..4096` (default `320`) |
| 10 | 2 | Height | Game height, `1..4096` (default `180`) |
| 12 | 4 | Payload length | `width × height × 3` |
| 16 | 8 | Sequence number | Monotonically increasing, starting at `1` |
| 24 | width × height × 3 | Pixel payload | Packed row-major red, green, blue bytes |

The receiver rejects invalid metadata, out-of-order sequences, cleanly
truncated headers, and truncated payloads. It publishes a frame only after the
entire validated payload arrives.

## Browser input protocol

The viewer forwards keyboard input only. For mouse and controller input
use the native macOS window or [scripted replay](replay.md) on either host.

The browser sends only `POST /input?generation=N` requests with a `text/plain` body of at
most 128 bytes. `N` comes from the frame response's `X-Speck-Generation` header
and is captured when the event is queued. The input controller rejects requests
from older runs with HTTP 412 before they can acquire input ownership or affect
the new game. The native input protocol is unchanged.

Each body has exactly three ASCII fields:

```text
<client-id> down <KeyboardEvent.code>
<client-id> up <KeyboardEvent.code>
<client-id> release -
<client-id> heartbeat -
```

Client IDs contain 1–64 ASCII letters, digits, hyphens, or underscores. The
accepted browser codes come from `runtime/crumb/keys.def`, the same catalog
used by compiler constants and native input.
Unsupported codes are ignored. Invalid UTF-8, field counts, kinds, client IDs,
truncated messages, and oversized bodies receive a safe error response.
The page serializes ordinary control requests so separate HTTP connections
cannot reorder a keydown and its later keyup.

One client owns control at a time. Its 250 ms heartbeat renews a one-second
lease; another client receives HTTP 409 and remains view-only until ownership
is released or expires. Blur, document hiding, and page exit send release-all.
If those messages cannot arrive because the browser, tunnel, or network
vanishes, lease expiry sends release-all. Thus a disconnected controller cannot
leave a key held indefinitely.

The Rust host translates validated browser messages into an 8-byte binary
record sent over the reverse direction of the existing loopback TCP socket:

| Offset | Bytes | Field | Values |
| ---: | ---: | --- | --- |
| 0 | 4 | Magic | ASCII `SPKI` |
| 4 | 1 | Version | `1` |
| 5 | 1 | Kind | `1` key transition, `2` release-all |
| 6 | 1 | Key | Stable CRuMB identifier from `runtime/crumb/keys.def`; zero for release-all |
| 7 | 1 | State | `0` up, `1` down; zero for release-all |

The C stream presenter accumulates partial records, validates every field, and
ignores malformed or unsupported records. Frame records continue in the other
direction with their original format, so logs, raw RGB payloads, and control
messages never share an unframed channel.

## Browser delivery and dependencies

The Rust host serves a small embedded HTML page and exposes the latest complete
frame through an HTTP long-polling endpoint. The canvas converts RGB8 to RGBA,
disables image smoothing, preserves 16:9, and prefers integer nearest-neighbor
scaling. The page translates `KeyboardEvent.code`, prevents interfering browser
defaults for supported game keys, and ignores repeat keydowns. It separately
reports framebuffer and controller connected/disconnected states. No browser
is required by automated tests.

The HTTP server and protocol implementation use only Rust's standard library.
The compiler adds `ctrlc` for portable Ctrl-C handling; its transitive platform
support is development tooling. The viewer HTML and its keyboard allowlist are derived at build time from
`runtime/crumb/keys.def` and embedded in the compiler. The same catalog defines
compiler constants, wire IDs, and native mappings; game bindings do not require
changes to these consumers.
None of those bytes are compiled or linked into a normal game. The `_dev`
stream presenter is likewise omitted from `speck build`, while the normal PPM
presenter is omitted from the `_dev` game.

## Acceptance commands

On macOS ARM64, exercise the same source in Cocoa:

```sh
cargo run -- run examples/keyboard_rectangle.spk
cargo run -- run examples/keyboard_rectangle.spk --frames 120
```

On Anfibio, run it through the browser presenter and use the printed ephemeral
port in the SSH tunnel:

```sh
cargo run -- dev examples/keyboard_rectangle.spk --port 0
ssh -L <printed-port>:localhost:<printed-port> anfibio
```

A/D and arrows move, Space toggles once per press, and Escape calls `quit()` in
the example. Presenter-specific key codes never enter Speck. Movement rules and
all later game mechanics remain user-authored `.spk` code.

## Runtime failure locations

Development builds retain source paths for failed bounds and integer
division/remainder guards. The terminal reports `path:line:column:` before the
existing failure message, including operations in imported modules. Lines and
Unicode character columns are one-based. Indexing points to the indexed
expression; arithmetic points to its expression or compound-assignment target.

Source reporting runs only in the failing branch and does not change operand
evaluation or the guard itself. Native `speck run` uses the same locations.
Ordinary `speck build` and the default LLVM emitter omit these paths and calls;
they keep the existing failure messages. This is source reporting for guarded
operations, not stack traces or general debug metadata.

On macOS ARM64, a minimal `print_i32(0)` program built to 34,744 bytes both
before and after this change with ordinary `speck build`. Located builds
intentionally retain paths used by their guard failures; their size depends on
the program and source paths.

The viewer reads dimensions from each validated frame and resizes its canvas when
a watched game changes resolution. RGB8 framing stays version 1; dimensions are
validated before allocation and payload length must exactly match width × height × 3.
