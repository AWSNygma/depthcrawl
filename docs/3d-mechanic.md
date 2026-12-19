# Proof of concept: head-coupled 3D without glasses

Depthcrawl tests one idea: a laptop's built-in camera can track your eyes well enough to turn the screen into a window onto a 3D scene. Some objects sit behind the glass and others stand out in front of it, and you see the depth by moving your head. The Nintendo 3DS used a lens on the screen to show each eye a different image. This game uses motion parallax instead: the picture updates for wherever your eye is. That works with one eye and with any normal display.

The game exists to give the mechanic a real use. An isometric dungeon crawler suits it well, because the camera stays at a fixed angle over a small, lit diorama that you look down into.

![The same moment rendered for an eye 18 cm left and 18 cm right of centre](eye-left-right.jpg)

![The view as the eye sweeps side to side](parallax.gif)

*These are offscreen renders made with `--shot`. They show what the screen displays for each eye position. In person you see the scene move against the window frame, which a flat GIF can only suggest.*

## How it works

![Side view of the screen, the tracked eye and the dungeon](diagram.svg)

The pipeline runs once per frame:

1. **Find the eyes.** `crates/facetrack` reads the MacBook camera at 1280×720 and 30 fps through AVFoundation. It turns Center Stage off, because Center Stage crops and pans the image and would break the geometry. Apple's Vision framework then finds face landmarks, including both pupils.
2. **Place the eye in millimetres.** `src/head.rs` uses a pinhole camera model. Distance comes from how far apart your pupils appear in the image, compared with an average adult spacing of 63 mm. The pupil spacing is corrected when your head turns. Left/right and up/down positions come from back-projecting the midpoint between your pupils. The result is in screen coordinates: the origin is the panel centre, +z points toward you, and the camera sits 94.6 mm above the centre.
3. **Smooth and predict.** A One-Euro filter (Casiez et al., 2012) removes jitter while you sit still and adds little lag when you move. The camera runs at 30 fps and the display at 120 Hz, so the eye position is extrapolated to the moment the frame will reach the panel. The extrapolation is capped at a few centimetres.
4. **Measure the window.** `src/display.rs` reads the panel's physical size (301.2 × 195.6 mm on this 14" MacBook Pro) and the window's position, so the game knows where the window sits on the glass in millimetres.
5. **Place the dungeon against the glass.** `src/view.rs` maps world metres to screen millimetres with a fixed rigid transform anchored at the hero. One world height at the hero, 0.8 m by default, lies exactly on the glass. Anything taller stands out toward you, and the floor and everything farther away recede behind the glass. The scale is 25 mm per world metre. The axis toward the viewer is stretched by 1.35 to exaggerate the depth. With the defaults, the hero's head is 28 mm in front of the glass, the floor under him is 21 mm behind it, and the back of the room is several centimetres deeper.
6. **Project from the eye.** The renderer draws the scene with Kooima's generalised off-axis perspective. The frustum runs from your eye through the four edges of the window. Points on the glass stay fixed on screen however you move. Points in front of the glass shift against your head movement, and points behind it shift with your head movement. Your eyes read that difference as depth.
7. **Keep it playable.** Mouse clicks are cast as rays from your eye through the cursor's point on the glass, so you can still click on the monster you see while you lean. Walls between your eye and the hero dissolve. Content standing out of the screen fades near the window border, so the frame doesn't visibly cut it off.

### The size of the effect

If you move 18 cm sideways at 56 cm from the screen:

- The hero's head (+28 mm) shifts about 9.5 mm across the glass, opposite to your movement.
- The floor under him (−21 mm) shifts about 6.5 mm with your movement.
- The 16 mm between the two is what makes him look like he stands on a floor below the glass. Deeper parts of the level, such as Abyss chasms, move more.

Meteors in the Meteor skill and the final boss fight spawn along the axis toward you and fall in from in front of the screen.

## Try it

```sh
./bundle.sh && open Depthcrawl.app
```

Allow camera access, then sit about an arm's length away with your face lit. During the first seconds of tracking, the game learns where you sit, and **R** re-centres later. Move your head slowly side to side and up and down. The top-left corner shows "3D on · eyes at N cm" while tracking works.

| Key | What it does for the 3D |
|---|---|
| T | Toggles head-coupled 3D, so you can compare it with a flat perspective |
| [ ] | Decreases / increases depth exaggeration |
| R | Re-centres on where you sit now |
| F2 | Cycles the head source between camera, mouse and fixed |
| F3 | Debug overlay with the eye position and frame time |

Closing one eye makes the effect stronger. With both eyes open, your eyes also agree that the pixels lie flat on the screen, and that weakens the illusion.

## What the proof of concept shows

Verified:

- Live on a 14" MacBook Pro (M5 Max, macOS 26), the camera finds the viewer and reports the eye distance on screen.
- The projection maths has unit tests. Points on the glass stay fixed as the eye moves, the anchor lands on the glass, and parallax goes in the right direction for points in front of and behind the glass.
- Renders for different eye positions show the expected parallax (images above).
- The game is complete enough to test the mechanic over a full play session. A scripted bot beats all four levels on 16 of 16 seeds.

Not yet measured:

- **Latency.** Camera exposure, the 30 fps frame interval and Vision processing add delay before the prediction step. Nobody has measured how much remains.
- **Camera field of view.** macOS reports 0° for this camera, so the game uses an estimate of 65°. An error here scales every distance estimate. If the depth seems to change as you move toward or away from the screen, this is the first value to check.
- **Pupil spacing.** The game assumes 63 mm. A viewer with a different spacing will be placed slightly too near or too far. `ipd_mm` in the settings fixes this.

Limits:

- It works for one viewer. Anyone else watching sees a distorted image.
- It is motion parallax only, without true stereo. The depth comes from movement, so it fades when you hold still.
- It is macOS only (AVFoundation, Vision, Metal through wgpu), and the physical sizes come from this display's reported dimensions.

## Where the code is

| File | Role |
|---|---|
| `crates/facetrack/` | Camera capture and Vision landmarks |
| `src/head.rs` | Pinhole eye position, One-Euro filter, prediction |
| `src/display.rs` | Physical panel and window size in mm |
| `src/view.rs` | World-to-glass map, off-axis frustum, picking rays |
| `src/app.rs` | Learning where you sit, the frame loop, feeding the eye into the view |
| `src/render/` | wgpu renderer, wall cutaway, edge fade |
