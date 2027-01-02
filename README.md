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
- **Versus** is a local two-player match. Each player chooses their own fighter.
- **Team Kombat** is two against two and **Free for All** is four on their own. Up to four people join on the fighter
  screen by pressing a direction on their controller. Player one chooses for the computer's fighters.
- **Online** plays Versus, Team Kombat or Free for All between computers. One creates a room, the others join with the
  same five digits and server. The server is a [matchbox](https://github.com/johanhelsing/matchbox) signalling server
  you run yourself. Everyone needs the same pak version.
- **Practice** shows your recent inputs against a stationary opponent. Health refills after a break in the action. There is no time limit.
- **Gallery** opens the disc browser, including non-roster characters, Konquest scenery and minigame artwork.
- **Exit** closes the game.

Each match is first to two round wins. A round ends on a knockout or after 60 seconds of combat. Higher health
wins at time. Draws award neither side a win. In a duel, the loser of the last round stays up dazed: the winner
steps close and presses **Special** for their finishing move from the disc. Any other hit just ends the match. A
button skips the finishing move after three seconds. **Enter** pauses and shows the controls, then resumes play. **J**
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
| Special | As in the move list, or U + I alone or with a direction | As in the move list, or L2 or 1 + 2 |
| Break an incoming combo | Forward + O after the second hit | Forward + Block |

**K** starts a quick fight on the title screen and becomes attack 4 during a fight. **O** now blocks.
The table assumes default OpenKumite bindings. The numbered inputs in Practice correspond to U, I, J and K.

Every fighter has the button strings of the original, style by style, with the changes of style inside them. Pause
with **Enter** and press **U** for the move list: Left and Right turn its pages, three styles and the special moves.
Try **I, I, L, U, J, J, J** with Scorpion. You can press the next buttons ahead of time. Forward always means toward
the opponent. High strikes miss a crouching fighter, mid ones break a low block and low ones a high block.
For specials, try **Back, Forward + U** with Scorpion or **Down, Forward + J** with Sub-Zero.
A spear pulls the opponent into striking distance and ice leaves them open for a follow-up. Step off the
attack line before a projectile reaches you, or crouch under it. A wide kick can catch someone circling.
Throws beat standing guard and deal damage on landing. The three lightning bolts are your breakers for the match.

Five arenas have a weapon of their own lying about: the Sky Temple, Kang's Tomb, the Red Dragon's hall once its gem
is broken, and the lower levels of the Beetle Lair and the Slaughterhouse. Stand near it and press the throw to take it;
changing style puts it back.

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

The builder reads the following files directly from the same USA disc used for the models. Rebuild older
paks from the disc: this version adds the arenas' walls, pillars, lights and effects, and the weapons that lie in five of them. Updating game logic alone cannot supply the recordings.

| Disc source | In-game use |
| --- | --- |
| `SNDSPS2/MSLASSET.MS2` | 434 samples including announcer calls, fighter voices, steps, menu sounds, weapons and combat effects |
| `SNDSPS2/MSLASSET.MS4` | 20 stereo music cues, using stream references and timings from the MS2 banks |
| `MOVIEPS2/{TITLEW,LOGOW,OPENINGW,QUADW}.SFD` | Original MPEG pictures and decoded stereo ADX sound |
| `MKDA.PAK` | Fighter and stage geometry, each strike's clip, timing, recovery, damage and height, the numbers of the special moves, button strings, move lists, particle effects, what happens when in a finishing move, both fighters' motion in shared clips, special-move props, hit and block sprites, HUD and menu images |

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
game samples motion clips to estimate reach using hands, feet and weapon tips.

The simulation is approximate. Strikes and strings follow the disc's tables, and so do the timing, damage, height,
projectile speed and waiting time of most special moves. Stun, pushes and reach are estimates. A flurry lands as one
blow with its damage added up. That clips run at sixty frames a second is taken from how fast bodies fall in them.
Parries and stances share simple rules and have no effects of their own. The floors, walls, pillars and levels of the
arenas come from the disc's collision data.
Weapons and the shapes of the hands follow the disc's own animation tracks. Darrius's blades have none and are placed
by eye, and so are the heads on Baraka's blade and in Scorpion's hand. Facial expressions are not used. Movement speeds, lighting and the camera differ from the PS2 game.
Some special attacks share effects and damage rules. Each fighter has one finishing move, in duels only. Its clips, particles,
cuts and the moment of each come from the disc. Which particles each kind of blood uses, how cut-off parts fall, the size of snowflakes, the
look of Raiden's bolt, when endless effects stop, and the order in which Darrius takes limbs off are estimates. So are the
ice about the legs, Sindel's rings and glow, Bo' Rai Cho's gas, where Noob's stars land and how much blood stays on the
floor: the game's program makes them, and they are set here by eye after a recording of the game. Scorpion's spine sags
but does not swing. Whoever wins the match plays their own victory clip. Its
speed, its length, the camera shots and what happens at which frame come from the disc: Scorpion's spear, the energy of
Raiden, Ermac and Sindel, the sounds and shouts, and the moment Kabal kicks the camera. What the numbers of most shots mean is worked
out from where the fighters end up, and the camera's distance is measured from a recording of the game. How far the camera flies after the kick
and when it comes back are measured from a recording of the game. Which shouts are of a kind, the way of the spear and its rope, the
camera of the finishing moves, the pause before a victory, and that rounds before the last end without one, are estimates.
Noob and Smoke change places without their smoke. Personal get-ups are not used. It rains in Sky Temple, with lightning whose times and light are measured from a recording of the game, and snows in the catacombs, which only the gallery shows. Yin Yang Island has its day and its
night. Fires, flags, guards, machines and beetles move as the arenas' scripts say. Whoever is knocked over an edge, through
a wall or a floor that breaks falls to the next level or to their death. Some traps are still missing: the pinecones of the
Lower Mines, the smasher of the Dark Prison, the statues and trees of Yin Yang that break, and the pillars of the Nexus. So
are the Kamidogu in the fight with Onaga, the trails of weapons from the ground, Konquest, the minigames and the Krypt.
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
