# Hellbender

![An orange spotted salamander, a firefly and a moonlit mountain lake](docs/title.png)

Twelve broods lie sleeping beneath the river. Something with too many eyes
has taken the deep. Swim out under the moon and bring them home.

**Your wake is a snare.** Swim around an eye, turn back and cross your own
glowing trail. Everything inside the loop gets caught. A small crooked loop
works just as well as a perfect circle. The glowing diamond follows you when
you run out of trail. If it slips away, try a tighter turn.

[Watch the 41-second gameplay recording](docs/recordings/hellbender.mp4)

## Play

From the Speck checkout, with its [native build tools](../../README.md#quick-start) installed,

```sh
# Apple silicon Mac, with music and sound effects
cargo run -- run games/hellbender/hellbender.spk

# Linux x86-64 or Apple silicon Mac, silent browser viewer
cargo run -- dev games/hellbender/hellbender.spk
```

The second command prints a local URL. Open it and focus the game.
For the standalone Mac executable, run
`cargo run --locked -- build games/hellbender/hellbender.spk --native`.
See [Distribution](#distribution) for the app bundle.

| Key | Action |
| --- | --- |
| Left / right or A / D | Choose a current or a gift |
| Enter | Dive, choose, skip a rescue celebration or try again |
| Arrows or WASD | Swim, including diagonally. Release to coast to a stop |
| Space | Dash in the current facing direction, briefly passing through danger |
| Esc | Pause, resume, return from results, or quit at the title |
| H | Open the field guide from the title or pause menu |
| M | Toggle sound |
| Q | Abandon a paused dive |

Left of **Current** is **Stillwater**. Start there for eight hearts, extra
recovery, slower sparks and more forgiving loops. Turn right for **Deluge**,
with four hearts, extra leeches and stronger guardians. Each difficulty keeps
its own best score and turns gold on the title screen after a win.

## Reading the river

![The salamander curves around two tethered spirits in Silk Sisters](docs/sisters.png)

- **Only the head takes damage.** Thread the rest of your body through danger.
  A ring around your head shows dash recovery. The first eye is harmless.
- **Follow the tells.** A shrinking ring warns of a shot. A dotted line marks
  a skater's charge. A guardian's heart is its eye. Catch it repeatedly, even
  if a wing, claw or tentacle hangs outside your loop.
- **Pink sisters share a fate.** Enclose both eyes at once. Try swimming
  around the midpoint of the thread connecting them.
- **Take a risk to heal.** Loop a gold light, or enclose an eye and at least
  two red sparks together. Each such loop lights one pip. Three pips restore
  one heart. A loop around sparks alone erases them for safety.
- **Molt every two pools.** Regain a heart and take one of two gifts for this
  dive. Pair Longtail with Feast to heal on group catches, or take Rapids
  and Bow Wave to carve paths through volleys.
- **Chain catches.** Each eye adds a step up to eight. You earn 100 points
  per eye times the new multiplier. A hit or 280 frames without a catch
  breaks the chain. An eye catch earns another 25 points per spark cleared.
  Gold is worth 125. A flawless pool pays 200. Surviving hearts pay 250 each
  at daybreak.

A loss ends the dive. The game saves records, victories and the sound setting,
using Speck slots 0–2, 4–6 and 3 respectively. The
[storage reference](../../docs/language.md#persistent-integer-slots) lists
paths and overrides. There is no account, network service or mid-run save.

## How it works

[The entry point](hellbender.spk) reads keys, steps the game, schedules the
music and draws the scene. The game has no engine extension or external
asset files. Copy this directory to use it with a compatible Speck compiler.

- [Wake](src/wake.spk) samples the path every three pixels. A dash spends
  exactly as much trail as the same route at swimming speed. A signed area
  test filters out reversals. An even-odd crossing test checks the captured
  polygon. [The swimmer](src/swimmer.spk) lights its interior with a matching
  scanline fill. The last few samples survive a seal for tail animation.
- [Pool](src/pool.spk) owns formations, movement, damage, upgrades and the
  dive state machine. [Spirits](src/spirits.spk) draws each behavior's tell.
- [Ink](src/ink.spk) builds all the art out of opaque or translucent
  rectangles. [The portrait](src/portrait.spk) follows two cubic curves.
  [The title](src/logo.spk) and [smaller type](src/type.spk) use hand-drawn
  glyphs. Quoted literals become zero-padded arrays of character codes.
- [Song](src/song.spk) plays a changing bass line and bell melody, with
  quicker percussion for guardians. All sound comes from `tone` and `noise`.

## Distribution

On Apple silicon, install the [Speck build tools](../../README.md#quick-start)
and FFmpeg. From a clean checkout of this revision, run

```sh
games/hellbender/package-mac.sh
```

The script uses the locked Cargo dependencies, renders the
[app icon](icon.spk) in Speck, and writes
`build/Hellbender-mac-arm64.zip`. Extract it and open `Hellbender.app`.
The bundle targets macOS 14.0 or later and includes the MIT license.
It uses Apple system libraries for graphics and audio. Its ad hoc signature
supports local use. Sharing it as a notarized Mac download requires a
Developer ID signature and notarization.

The compiler, intermediate files, application bundle and archive are build
outputs. SDK versions and archive metadata may change the resulting bytes.
Linux x86-64 players can build and play from source using the browser command
above. The viewer is silent and starts on a local address.

## Verification

Run `games/hellbender/test.sh` from the checkout. It builds and runs
[rule checks](tests/rules.spk) and a [steering pilot](tests/route.spk) in
temporary storage. The pilot observes game positions and uses the same
movement, dash and menu actions as a player. It must win on all three
difficulties within a fixed frame budget. The first-pool replay also checks
that the game drew its rescue banner through the normal entry point.

```sh
cargo run --locked -- replay games/hellbender/hellbender.spk games/hellbender/tests/first-light.keys
```

Open `build/frame.ppm` to see the first rescue. The
[complete Current keyboard recording](docs/recordings/current.keys) drives
the entry point through all twelve pools. It is the input behind the
gameplay video's highlights. The video includes the game's procedural audio.
See the [replay guide](../../docs/replay.md) for the script format.
