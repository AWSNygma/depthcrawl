# Depthcrawl

A Diablo-style action RPG with four levels, its own renderer, and procedurally built models. It is written for a 14" MacBook Pro (M5 Max). The FaceTime camera tracks your eyes, and the game renders an off-axis perspective from that eye position. The screen behaves like a window into a diorama: the floor sits behind the glass, while the hero, monsters and meteors rise out in front of it. You see the effect by moving your head. No glasses are needed.

![Parallax as the eye moves](docs/parallax.gif)

**[How the head-coupled 3D works, and what this proof of concept shows →](docs/3d-mechanic.md)**

## Run

```sh
./bundle.sh            # cargo build --release, then builds and ad-hoc signs Depthcrawl.app
open Depthcrawl.app    # macOS will ask for camera access the first time
```

Launch the game through the .app. If you start the bare binary from a terminal, macOS may not give its window focus, and camera permission is tied to the bundle id `com.markbaldwin.depthcrawl`.

Sit about an arm's length away with your face lit. During the first seconds of tracking, the game learns your normal viewing position (45 steady samples). Press **R** to re-centre later.

## The game

| Level | Theme | Boss |
|---|---|---|
| 1 | Crypt | Bonelord Varric |
| 2 | Caverns | Broodmother |
| 3 | Hellforge | Forgemaster Kragg |
| 4 | Abyss | Malgrath, the Hollow King |

Each level is generated from a seed. The Crypt and Hellforge are built from rooms and corridors, the Caverns from cave cells, and the Abyss from islands over a void. Levels also have pits, water, lava and props. Monsters include champion packs and a unique boss per level. Loot drops with random affixes, and you gain levels and stat points.

## Controls

| Input | Action |
|---|---|
| Left click | Move, attack, pick up |
| Shift + left click | Attack in place |
| Right click | Fireball |
| 1 / 2 / 3 / 4 | Frost Nova / Leap / Chain Lightning / Meteor |
| Q / E | Health / mana potion |
| I or B / C | Inventory / character |
| Tab or M | Map overlay |
| H or F1 | Help |
| Enter or Space | Start (title screen) |
| T | Toggle head-coupled 3D |
| R | Re-centre the viewing position |
| F | Fullscreen |
| F2 | Head source (camera / mouse / fixed) |
| F3 | Debug overlay |
| [ ] | Less / more depth |
| Esc | Menu and settings |

## How the 3D works

- `crates/facetrack` runs AVFoundation and Vision face landmarks on a background thread, with Center Stage off. `src/head.rs` turns the landmarks into an eye position in millimetres relative to the screen centre, using the inter-pupil distance and the camera FOV, then smooths it and predicts it forward.
- `src/view.rs` treats the glass as the plane z = 0, measured in millimetres. A rigid map from world metres to millimetres is anchored at the hero. `plane_height` sets which height at the hero lies exactly on the glass, and `depth` exaggerates the axis toward you. The projection is Kooima's generalised off-axis frustum from the tracked eye, so the image stays correct for where you actually are. The mouse ray is cast from your eye through the cursor's point on the glass, so clicking stays accurate when you lean.
- `src/display.rs` reads the physical panel size and the window position, so the frustum matches the window's real size in millimetres.
- Walls between you and the hero dissolve. An edge fade hides pop-out geometry where the window border would cut it.

## Engine

- wgpu 30 with forward rendering into 4x MSAA `Rgba16Float`, up to 64 point lights, a 2048 px lantern shadow map, instancing, additive glow and billboard particles. Post-processing is a 6-level dual-filter bloom, then ACES tonemapping. Shaders are in `src/render/shaders/`.
- `src/models.rs` builds every mesh in code: tile sets for the 4 themes, props, loot, effects, and 18 creature skins. `src/anim.rs` animates them as rigid-part skeletons (humanoid, spider, flyer, hound, blob) with procedural animations.
- `crates/sfx` synthesises all sound and ambience at runtime with cpal. The game ships no audio files.
- egui draws the HUD and menus.

## Settings

The game saves settings to `~/Library/Application Support/Depthcrawl/settings.json` and you can change them in the Esc menu. The ones that matter most for 3D are:

- `depth` (default 1.35): exaggeration toward the viewer. You can also change it with `[` and `]`.
- `plane_height` (default 0.8 m): which height at the hero sits on the glass. Raise it to push more of the scene behind the screen.
- `zoom` (25 mm per world metre), `pitch_deg` (52), `yaw_deg` (45).
- `ipd_mm`, `smoothing`, `prediction`, `flip_x`: tracker tuning.
- `edge_fade`, `bloom`, `exposure`, `shadows`, `render_scale`.

## Test modes

```sh
cargo test --release                                   # view maths, level generation, items, etc.
./target/release/depthcrawl --autoplay --seeds 16      # a bot plays the whole game headless on each seed
HOME=/tmp/dc-home ./target/release/depthcrawl --shot out.png --level 3 --showcase --hud \
    --eyes "-120,40,550;120,40,550" --size 2940x1912   # offscreen render, one PNG per eye position
```

Other `--shot` flags are `--panels`, `--title`, `--frames N` and `--seed S`. Setting `HOME` to a scratch directory keeps the test runs away from your saved settings.

## Status

Verified:
- 15 unit tests pass, and the build has no compiler warnings.
- The autoplay bot beats all four bosses on 16 of 16 seeds, taking about 8 to 9 minutes of game time per run.
- Headless renders of every level, the HUD, the panels and the title screen have been checked by eye.

- It runs live in a window on a 14" MacBook Pro (M5 Max, macOS 26), and the camera tracks the viewer.

Not yet verified:
- Frame pacing at 120 Hz and the tracking latency.
- The camera FOV (65°), which is an estimate. If depth looks wrong when you move toward or away from the screen, this value is the first to check.
- How the synthesised sound actually sounds.
