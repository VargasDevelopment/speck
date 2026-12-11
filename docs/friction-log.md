# Language friction log

This log preserves observations from earlier implementation slices; references
to what came "next" describe that slice. BOOTS and Boots Ascent now exist. See
the [roadmap](roadmap.md) for current priorities. Observed friction should
guide language work without making every familiar feature a requirement.

## Resolved in the language-ergonomics slice

- Effect-only user functions now return `void`; effect-only CRuMB built-ins are
  represented as real `void` calls rather than values.
- Common numeric mutation now has statement-level `+=`, `-=`, `*=`, and `/=`.
- Moving between `i32` pixel coordinates and `f32` simulation values is
  explicit and predictable through `i32(...)` and `f32(...)`.
- Named dimensions, speeds, and flags can use immutable top-level constants.
- Boolean conditions compose with short-circuiting `&&` and `||`.

## Resolved in the modulo slice

- Platformer sketches needed wrap and grid math, and the playground friction
  log recorded "There's no modulo??". The `%` operator on `i32` operands,
  plus `%=` compound assignment statements, now covers it. `%` shares division's
  compile-time constant checks and runtime zero/overflow guard, and remains
  rejected for `f32` until a real sketch demands floating remainder.

## Partially addressed, still under evaluation

- `i32` and `f32` are precise and make conversion points clear, but we still
  need more manual visual sketches before deciding whether the names feel
  pleasantly explicit or unnecessarily mechanical.

## Explicitly deferred

- Alternative names, aliases, or renaming for `i32` and `f32`.
- Completion for built-ins and declared functions.
- Language-server functionality.

Syntax highlighting is now available through the VS Code / Cursor extension.
The remaining editor and naming questions stay open; this slice does not silently
discard them or treat them as language requirements prematurely.

## Input-slice observations

- A fixed set of readable `KEY_*` names plus `key_down`, `key_pressed`, and
  `key_released` was enough to express the infrastructure rectangle without an
  enum feature, input syntax, or presenter concepts.
- Browser long polling has no durable controller connection, so focus messages
  alone cannot guarantee release after a vanished tab or tunnel. A small
  controller heartbeat lease solved that host-lifecycle problem without
  changing Speck or creating a generalized event system.
- Movement helpers, action mapping, rebinding, arbitrary key enumeration, and
  physics remain unevaluated. The next manually written controllable rectangle
  and BOOTS sketch should determine whether any of them represent real friction.

## External contour sketch: periodic math

TIDELINES in the separate `speck-showcases` project draws moving contour lines
from two crossing periodic waves. Its first version needed a local parabolic
wave approximation and manual range reduction. `sin(angle: f32) -> f32` now
expresses that operation directly through the host math library; the sketch
keeps its animation phase bounded. This earns one small math builtin without
adding a general vector, animation, or graphics subsystem.

BOOTS and PULSE also use small game-owned bitmap label tables. Those are
concrete text-authoring friction, but they do not yet establish a runtime
string or font API contract.

## Hellbender

- A variable number of live particles, shots and wake points share a fixed
  upper bound. Repeating empty records hid the layout. `[..]` initializes
  a checked array recursively. LLVM zero initializers avoid a large IR literal.
- A field guide and a dozen level names made numeric label IDs difficult
  to proofread. Quoted literals populate existing `i32` arrays with Unicode
  scalar values. The program still owns glyphs, positioning and line breaks.
- Packed RGB palettes became legible with `0x` integers. The one new drawing
  operation, `blend_rect`, composes glows and water onto existing colors.
  The game draws its own circles, plants, characters and scanline fills.
- Steering, normalizing directions and moving a fixed distance along a wake
  earned `sqrt(f32)`. The vector operations and capture test remain Speck.
- Playing through the title and tutorial repeatedly required real held keys
  and transitions. [Replay](replay.md) drives the existing lifecycle with
  isolated records and no window. [The pilot](../games/hellbender/tests/route.spk)
  tests complete routes through the game rules separately.
- Launching an app from its bundle exposed a presenter assumption. Cocoa
  may have selected regular activation already. The presenter now checks
  before requesting a change. A plain native build avoids embedding source
  locations in the copy that goes to players.
