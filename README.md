# Mortal Kombat Deception for OpenKumite (BETA)

Use your own PlayStation 2 USA disc (SLUS-20881) to build a standalone [OpenKumite](https://github.com/openkumite/openkumite)
pak. If you already have the local Mac build, open **Mortal Kombat Deception.app** or **Play MKD.command** in the output folder. Press **K**
on the title screen for Scorpion vs Sub-Zero, or **J** to watch them fight at the Sky Temple. Press **Enter**
during the demo to take over Scorpion.

## Play

The original animated title plays on launch. **Enter** opens the mode menu. **I** on the title or mode menu
plays the studio logo and opening movie. Any key skips playback. The mode menu plays the original four-panel
attract movie after 45 seconds of inactivity. The quick fight and demo shortcuts work during the title movie.

Use **Up / Down** and **Enter** to choose a mode. Move with the arrow keys, use **I** to switch costumes and
**Enter** to confirm a fighter or arena. The roster has 24 fighters with two costumes each. All 22 selectable
arenas are available from the start.

- **Kombat** lets you choose your fighter, CPU opponent and arena.
- **Arcade** puts you through five matches ending with Onaga. Press Enter after each match to advance or retry.
  Beat Onaga to see the champion screen and the two ending illustrations for your fighter.
- **Versus** is a local two-player match. Choose both fighters in order before the match.
- **Practice** shows your recent inputs against a stationary opponent. Health refills after a break in the action. There is no time limit.
- **Gallery** opens the disc browser, including non-roster characters, Konquest scenery and minigame artwork.

Each match is first to two round wins. A round ends on a knockout or after 60 seconds of combat. Higher health
wins at time. Draws award neither side a win. **Enter** pauses and shows the controls, then resumes play. **J**
while paused restarts the match. **Esc** during play returns to selection. From pause or the results screen it
returns to the main menu. **Enter** after a match plays a rematch or continues the ladder.

| Action | Solo default | OpenKumite input |
| --- | --- | --- |
| Walk or dash | Left or Right, double-tap to dash | Left or Right |
| Circle the opponent | Up or Down | Up or Down |
| Jump toward or away | Up + Left or Right | Diagonal up |
| Jump straight up | Up + O | Up + Block |
| Crouch | Down + Left or Right | Diagonal down |
| Attack | U, I, J, K | Square, Triangle, Cross, Circle (1, 2, 3, 4) |
| Block high or low | O, or Down + O | R2 or Target, add Down to block low |
| Uppercut or sweep | Down + I or Down + K | Down + 2 or Down + 4 |
| Lunge or spinning kick | Forward + I or Forward + K | Forward + 2 or Forward + 4 |
| Throw | U + J | R1 or 1 + 3 |
| Change fighting style | L | L1 or Tag |
| Special | U + I | L2 or 1 + 2 |
| Break an incoming combo | Forward + O after the second hit | Forward + Block |

**K** starts a quick fight on the title screen and becomes attack 4 during a fight. **O** now blocks.
The table assumes default OpenKumite bindings. The numbered inputs in Practice correspond to U, I, J and K.

Try **U, U, J** at close range. You can queue the next two hits. Forward always means toward the opponent.
In addition to the special shortcut, try **Back, Back, U** with Scorpion or **Down, Forward + J** with Sub-Zero.
A spear pulls the opponent into striking distance and ice leaves them open for a follow-up. Step off the
attack line before a projectile reaches you, or crouch under it. A wide kick can catch someone circling.
Throws beat standing guard and deal damage on landing. The three lightning bolts are your breakers for the match.

Press **L** twice from the opening stance to draw a weapon. The third style has longer reach on weapon strikes,
with a damage penalty when you get hit. Noob-Smoke cycles between two unarmed styles. The bar beneath the style
name displays special recovery.

For local two-player matches, player one uses **WASD**, **F G V B**, **H** and **Tab**. Player two uses the
**arrow keys**, **; ' . /**, **backslash** and **comma**. These bindings are in movement, four attacks,
style and block order. The selectors accept one keyboard before the match starts.

In the gallery, use Left / Right to change category and Up / Down to change archive. Use U / I to cycle items
and J to switch between models and pictures. K starts a quick fight from a fighter archive. Enter opens the
inspector. Use the arrows to orbit and zoom, U / I to change clips, J to pause, K to hide the interface, and
Esc to go back.

## Disc media

Version 0.4 reads the following files directly from the same USA disc used for the models. Rebuild older
paks from the disc to include these files. Updating game logic alone cannot supply the recordings.

| Disc source | In-game use |
| --- | --- |
| `SNDSPS2/MSLASSET.MS2` | 303 samples including announcer calls, fighter voices, steps, menu sounds, weapons and combat effects |
| `SNDSPS2/MSLASSET.MS4` | 20 stereo music cues, using stream references and timings from the MS2 banks |
| `MOVIEPS2/{TITLEW,LOGOW,OPENINGW,QUADW}.SFD` | Original MPEG pictures and decoded stereo ADX sound |
| `MKDA.PAK` | Fighter and stage geometry, special-move props, hit and block sprites, HUD and menu images |

The builder converts audio to PCM at the disc sample rates. The game decodes the movies with
`filmcraft-mpeg2v` 0.9.0 (MIT or Apache-2.0). There are no synthesized effects, generated movie clips
or external music sources. Unavailable media stays silent or hidden. The gallery and ending cards have
no score. The named music banks identify several arenas. Assignments for numbered tunes, voice triggers,
loop choices and placement of visual effects are estimates. This build uses a subset of the disc's media.

## Beta features and limitations

This is an unofficial local adaptation. The [converter](https://github.com/openkumite/ok_mk_deception_converter)
reads fighter models, motion clips, stages and images from the disc. OpenKumite runs new rules, hit detection,
timing, effect playback and CPU behaviour. Fighters move on a bounded 3D floor.
The camera orbits with the line between them and adjusts distance with spacing. On loading a fighter, the
game samples motion clips to estimate strike timing and reach using hands, feet and weapon tips.

The simulation is approximate. It uses a common circular arena boundary and a subset of attacks and
combos. Weapon attachments, damage, movement speeds, lighting and the camera differ from the PS2 game.
Some special attacks share effects and damage rules. Interactive hazards, multi-level falls, fatalities,
Konquest, minigame rules and the Krypt video library remain outside this build.
The original executable is not used. The viewer groups clips with the same name. The game clears loose
objects near the fighters to keep the camera clear.

## Gameplay checks

Use Scorpion and Sub-Zero in Beetle Lair Practice to compare the starting view with the disc. Hold Up to circle
the stationary fighter, walk forward to close range, then move back until the camera pulls out. The reference
is about 46% of the screen height at the start, roughly two thirds in close and 29% at distance. Wide displays
show more of the scenery on either side. Pause with Enter to review controls, then press J to reset spacing.

## Build and open

In OpenKumite, open **Game data → Pak builders**, add `mk_deception.builder` from a file, then choose the game
and select your disc image. The module contains the converter and WebAssembly logic. No game data ships in it.
Keep the resulting `mkd.pak` for your own use.

To build from source, install stable Rust and the WASI target. The first Cargo build compiles the game logic.
Use the directory containing this README as the working directory.

```sh
rustup target add wasm32-wasip1
mkdir -p out
cargo run --locked --release -- mkd out/mkd.pak --mkd "/path/to/Mortal Kombat - Deception (USA).chd"
openkumite out/mkd.pak
```

The input can also be an ISO, a CUE with its BIN files, or a supported archive such as ZIP or 7z.
The USA disc produces about 1.38 GB. Conversion uses temporary storage beside the destination. A failed build
leaves a previous finished pak in place. The completed pak plays without the disc, builder or converter.

With a sibling checkout of [ok_pak_common](https://github.com/openkumite/ok_pak_common), make the installable
module from the same code using the shared build script.

```sh
CARGO_ARGS=--locked sh ../ok_pak_common/build_module.sh . out
```

On macOS, place the local OpenKumite executable at `out/openkumite` and use `sh macos/bundle.sh` to package
the game. This uses the icon and metadata from a sibling `openkumite` checkout, builds a small launcher and
signs the app locally. The result contains your pak. Rebuild the app when replacing the pak. Keep it private.

## Project and checks

- `src/` implements the shared `PakBuilder` interface, native `pak-mkd` CLI and installable module.
- `game/` builds to `logic/mk_deception.wasm`. The builder embeds it as `logic.wasm` alongside OpenKumite's
  root `manifest.json`. The converter's own index lives at `assets/manifest.json` and references files under
  `assets/<archive>/`. Conversion threads write to the job's work directory and the pak writer visits the files
  in deterministic order.
- `sh check.sh` checks formatting, Clippy and tests, including a synthetic disc, failure cleanup and match rules.
  Set `MKD_DISC` to test a whole conversion and checksums. Set `OK_MKD_PAK` to scan a completed pak and try its
  fighters and arenas, decode all four movies and check audio transitions. Set `OPENKUMITE` as well for a rendering test with the engine and GPU.

```sh
MKD_DISC="/path/to/disc.chd" OK_MKD_PAK="$PWD/out/mkd.pak" OPENKUMITE="/path/to/openkumite" sh check.sh
```

MIT license. This project is unaffiliated with Warner Bros. Entertainment and NetherRealm Studios. Mortal Kombat
is a trademark of its owner. The source repository contains no disc data.
