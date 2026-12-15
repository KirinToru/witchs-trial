# Witch's Trial Player Manual

## Gameplay Overview

Navigate through precision platforming maps, avoid lethal void tiles and hazards, solve movement puzzles with pushable crates, activate checkpoints, and touch the level exit portal.

### Campaign & Maps (`assets/maps/`)

- `levels.cfg` - configures the campaign start map (`start=demo.tmx`) launched directly from `PLAY` and optional `next.<map>=<next_map>` progression shown as `NEXT LEVEL` on `Level Complete`.
- `demo.tmx` - playable demonstration level (`107x30`) combining movement challenges, interactive notes, crates, castle visuals, hazards, and a hidden door leading to `secret.tmx`.
- `secret.tmx` - connected secret room (`30x10`) featuring the animated Cat NPC, pushable crates, thank-you note, and return door back to `demo.tmx` (any map can also be launched directly via developer CLI flag `--map <map.tmx>` or `-m <map.tmx>`).

### Mechanics and Entities

1. **Witch Form (Default)**:
   - Balanced horizontal running speed (250 px/s) and jump height.
   - Data-driven per-animation PNG strips in `assets/player/witch/` (`idle.png`, `walk.png`, `run.png`, `crouch.png`, `jump.png`, `fall.png`, `dash.png`, `slide.png`, `push.png`; `36x36` px cells scaled to `40x40` px, optional `assets/player/beast/` art overrides, and `anim.cfg` timings) with automatic alpha-channel alignment and frame count detection (`Idle` natural blink 2.40s/0.15s, `Walk` < 180 px/s, 6-frame `Run` >= 180 px/s at 0.048s/frame, `Push`, `JumpPrep` held while charging grounded jumps, `Jump`, `Fall`, `WallSlide`, `0.15s` `DashFreeze` `dash1` -> `dash2`, and `Dash` holding `crouch.png`).
   - Experimental grounded charge jump: holding `Space` on the ground enters a `JumpPrep` (`crouch.png`) crouch slide that smoothly decelerates horizontal motion (`JUMP_CHARGE_GROUND_FRICTION = 900 px/s^2` on normal ground, `JUMP_CHARGE_ICE_FRICTION = 180 px/s^2` on ice) while charging jump strength from `55%` (`JUMP_CHARGE_MIN_RATIO`) up to `100%` over `0.35s` (`JUMP_CHARGE_MAX_TIME`), launching on release without exceeding the existing max jump height; releasing without `A`/`D` preserves remaining slide speed, holding `A`/`D` aims facing while crouched and applies run launch speed (or keeps faster same-direction dash/bhop/ice momentum without airborne clamping), `Shift` cancels crouch into an air dash, `S + Space` drops cleanly through one-way platforms, and mid-air wall-jumps / coyote-time jumps remain immediate on press.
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

5. **Interactive Notes (`NoteObject`), Doors (`DoorObject`), Checkpoints & Cat NPCs (`CatNpc`)**:
   - Readable instructional panels placed in Tiled `<objectgroup>` layers.
   - Standing near a note, door, checkpoint, or Cat NPC displays a `[W]` world prompt above it; pressing `W` or `Up Arrow` follows a clear priority order: close open note -> open nearby note -> transition through nearby door -> save checkpoint -> talk to Cat NPC.
   - Activating any checkpoint with `W` or `Up Arrow` (including re-saving updated world state on a previously used checkpoint) saves your position, active Witch/Beast form, and multi-room world snapshot, plays the checkpoint save sound, and displays a rising, fading `"Saved"` popup above the checkpoint.
   - Doors (`Class = door` with `door_id`, `target_map`, and optional `target_door`) smoothly fade to the target room while preserving visited room states (collected Moons, crate positions, active Beast form) and multi-room checkpoint snapshots across death respawns.
   - Press `W`, `Up Arrow`, `Space`, `Enter`, or `Esc` to close an open note panel and resume play.
   - Renders note panels with optional `assets/ui/note_paper.png` if provided, or falls back to a dark translucent panel matching the Pause screen.
   - Cat NPCs (`ts_main` tile 2, `assets/npc/ss_cat.png`, `assets/npc/cat_lines.cfg`) are non-colliding animated easter-egg companions that emit rising, fading random speech lines without immediate repeats when interacted with.

## Controls

| Key | Action |
| --- | --- |
| `A` / `D` or `Left` / `Right` | Move Left / Right |
| `Space` | Hold on ground to charge jump (`JumpPrep`), release to launch / Immediate Wall Jump & Coyote Jump / Close open note |
| `Shift` | Air Dash |
| `S` or `Down` | Drop through one-way platforms, slide down wall in Beast form, and navigate down in menus |
| `W` or `Up` | Interact with doors, checkpoints, notes, Cat NPCs, and navigate up in menus |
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
