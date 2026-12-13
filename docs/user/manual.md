# Witch's Trial Player Manual

## Gameplay Overview

Navigate through precision platforming maps, avoid lethal void tiles and hazards, solve movement puzzles with pushable crates, activate checkpoints, and touch the level exit portal.

### Available Maps (`assets/maps/`)

- `demo.tmx` - playable demonstration level combining movement challenges, interactive notes, crates, castle visuals, and hazards.
- `test_func.tmx` - targeted test map for gameplay mechanics and functional tiles.

### Mechanics and Entities

1. **Witch Form (Default)**:
   - Balanced horizontal running speed (250 px/s) and jump height.
   - Data-driven per-animation PNG strips in `assets/player/witch/` (`idle.png`, `walk.png`, `run.png`, `crouch.png`, `jump.png`, `fall.png`, `dash.png`, `slide.png`, `push.png`; `36x36` px cells scaled to `40x40` px, optional `assets/player/beast/` art overrides, and `anim.cfg` timings) with automatic alpha-channel alignment and frame count detection (`Idle` natural blink 2.40s/0.15s, `Walk` < 180 px/s, 6-frame `Run` >= 180 px/s at 0.048s/frame, `Push`, `JumpPrep` 0.06s without input delay, `Jump`, `Fall`, `WallSlide`, `0.15s` `DashFreeze` `dash1` -> `dash2`, and `Dash` holding `crouch.png`).
   - Air dash burst with 150 ms freeze impact (`DASH_FREEZE_DURATION = 0.15s`) and velocity taper.
   - Wall sliding with speed clamping on vertical surfaces.
   - Strict 1 wall-jump limit against the same wall surface until resetting on solid ground.
   - Bunny hop momentum preservation when timing jumps upon landing.

2. **The Beast Form**:
   - Activated upon touching the Moon collectible item (rendered from `ts_main.png` tile 1 with a pale-yellow 2D point light glow; disappears immediately on pickup, stays collected across checkpoint respawns if saved at a checkpoint, and reappears on full level restart).
   - Augmented movement and jump capabilities (+40% horizontal speed, +25% jump velocity impulse, +35% dash speed to 810 px/s, and +50% dash duration to 0.30s).
   - Wall sticking allows gripping walls indefinitely.
   - Spike immunity buffer: on spike contact, rather than dying, reverts to Witch form with 2.0s invulnerability (i-frames) and knockback impulse.

3. **Ice Surfaces**:
   - Low friction and gradual acceleration.
   - Jumping off ice maintains full horizontal velocity in the air without artificial speed capping until landing or counter-steering.

4. **Pushable Crates (`PushableBox`)**:
   - Heavy wooden crates (rendered from `ts_main.png` tile 10) that can be pushed horizontally by the player or shoved with dash momentum.
   - Pushing multiple crates in a contiguous row (chain pushing) with flush (`0.0 px` gap) crate-to-crate contact and collision resolution.
   - Realistic friction slide deceleration: releasing the push key allows the crate to smoothly coast and decelerate under ground or ice friction.
   - Crates treat both `Spike` and `Void` colliders as solid blocks (without disappearing), safely resting on top or stopping at their sides.

5. **Interactive Notes (`NoteObject`) & Checkpoints**:
   - Readable instructional panels placed in Tiled `<objectgroup>` layers.
   - Standing near a note or checkpoint displays a `[W]` world prompt above it; pressing `W` near a note opens the centered note panel and pauses simulation timers cleanly, while pressing `W` near a checkpoint sets the respawn point and saves the current form (Witch or The Beast) along with the current map world snapshot (collected Moons and pushable crate states) for subsequent respawns.
   - Press `W`, `Space`, `Enter`, or `Esc` to close the panel and resume play.
   - Renders with optional `assets/ui/note_paper.png` if provided, or falls back to a dark translucent panel matching the Pause screen.

## Controls

| Key | Action |
| --- | --- |
| `A` / `D` or `Left` / `Right` | Move Left / Right |
| `Space` | Jump / Wall Jump / Bunny Hop / Close open note |
| `Shift` | Air Dash |
| `S` or `Down` | Drop through one-way platforms |
| `W` | Interact with checkpoints, open/close notes, and navigate up in menus |
| `Up` | Navigate up in menus |
| `Enter` | Confirm menu selection / Close open note |
| `R` | Hold to restart level from beginning |
| `F3` | Toggle Diagnostic HUD, collider overlays, and hidden `ts_main` functional tiles |
| `F4` | Quick cycle window mode (Windowed, Borderless, Exclusive) |
| `Esc` | Pause / Close open note / Back to menu |

## Settings and Configuration

The in-game Settings menu allows adjusting:

- **Window Mode**: Windowed, Borderless Fullscreen, Exclusive Fullscreen.
- **VSync**: Enable or disable vertical synchronization.
- **Match Timestep**: Automatically synchronizes target frame rate with the physics simulation frequency.
- **Lock FPS**: Unlimited, 30, 60, 90, 120, 144, 165, 180, 240, 300 FPS.
- **Timestep Mode**: Dynamic or fixed tick rates (30 Hz to 300 Hz) with sub-frame interpolation.
- **Auto Bunny Hop**: Automatically buffers continuous jumps when holding Space.
- **Shader**: Cycles between `PSX` (classic 15-bit RGB555 color quantization, 4x4 Bayer dithering, soft scanlines, subtle vignette), `CRT` (aggressive retro CRT with gentle screen curvature, RGB chromatic aberration, strong scanlines, vertical RGB phosphor mask, 12-bit dithering, contrast lift, and deeper vignette), and `OFF` (raw pixel art without retro shader, keeping 2D point lighting active during gameplay).
- **Music Volume**: Adjusts background music volume from 0% to 100% in 10% increments (default 70%; pauses during Pause and resumes from the exact paused position).
- **SFX Volume**: Adjusts gameplay and menu sound effect volume from 0% to 100% in 10% increments (default 80%).
- **Graphics Backend**: Auto, Vulkan, DirectX 12, Metal, OpenGL (applies on game restart).

All settings persist automatically to `settings.cfg` next to the executable.
