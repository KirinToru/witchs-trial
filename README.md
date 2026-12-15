# Witch's Trial

Witch's Trial is a 2D retro-style precision platformer built from scratch in Rust with custom hardware-accelerated rendering.

## Overview

The game emphasizes tight, responsive platforming kinematics, deterministic physics simulation, and modern multi-backend graphics:

- Pure 2D platformer kinematics featuring an experimental grounded charge jump (holding `Space` smoothly decelerates in a `JumpPrep` crouch slide at `900 px/s^2` on ground or `180 px/s^2` on ice and scales jump height from `55%` to `100%` of max impulse over `0.35s`, launching on release while keeping remaining slide momentum or boosting/preserving faster same-direction dash/bhop/ice speed when holding `A`/`D`; `Shift` cancels crouch into dash, `S + Space` drops through one-way platforms, while wall-jumps and coyote-time air jumps stay immediate), coyote time, jump buffering, wall sliding, air dashing with smooth taper, and momentum chaining.
- Data-driven per-animation character PNG strips in `assets/player/witch/` (`idle`, `walk`, `run`, `crouch`, `jump`, `fall`, `dash`, `slide`, `push`, `36x36` px cells rendered at `40x40` px) plus optional `assets/player/beast/` overrides and editable `anim.cfg` timings, with automatic frame count and alpha-channel bounds detection (`Idle` blinking `2.40s`/`0.15s`, `Walk` < 180 px/s, 6-frame `Run` >= 180 px/s at `0.048s`/frame, `Push`, `JumpPrep`, `Jump`, `Fall`, `WallSlide`, `0.15s` `DashFreeze` `dash1` -> `dash2`, and `Dash` holding `crouch.png`).
- Playable campaign configured via `assets/maps/levels.cfg` (`start=demo.tmx` plus optional `next.<map>=<next_map>` progression; `PLAY` launches directly without a `Map Select` screen, while developers can pass `--map <name>` / `-m <name>` to load any map directly). Ships with `demo.tmx` (`107x30`) and the connected secret room `secret.tmx` (`30x10`), loaded with a data-driven `.tsx` tileset parser (`ts_castle`, `ts_castle_extra`, `ts_bricks`, `ts_prototype`, `ts_main`, and any future external or embedded Tiled tilesets) where non-collectible technical `ts_main` tiles remain hidden outside `F3` debug mode, while active pushable crates (`ts_main` tile 10) and uncollected `Moon` items (`ts_main` tile 1) render directly from `ts_main.png`.
- Inter-room doors (`ts_main` tile 4 + Tiled `<objectgroup>` objects with `Class = door` and `door_id` / `target_map` / `target_door` properties) supporting `[W]` fade transitions between rooms with full per-room state persistence (collected Moons, crate positions, active Beast form, and multi-room checkpoint snapshots).
- Animated non-colliding Cat NPC (`ts_main` tile 2, `assets/npc/ss_cat.png`, `assets/npc/cat_lines.cfg`): loops through 15-frame idle animation in the lit `World` pass and displays rising, fading, no-immediate-repeat speech lines in `Overlay` on `[W]`.
- Strict wall-jump limit preventing continuous climbing on the same vertical wall surface until grounded.
- The Beast transformation: collecting the Moon transforms the player into The Beast, granting increased speed and jump force, wall sticking, and 2.0s invulnerability (i-frames) with knockback on spike damage instead of instant death.
- Ice tile mechanics: slippery surfaces with low friction and acceleration, maintaining full horizontal momentum upon airborne jump.
- Pushable crates (`PushableBox`): 2D physics with sub-stepping, realistic friction slide deceleration upon key release, flush (`0.0 px` gap) chain pushing and collisions, and treating `Spike` and `Void` colliders as solid blocks without disappearing.
- `512x288` (16:9) aspect-preserving world camera paired with a `640x360` UI camera, repeating parallax background (`BG_PARALLAX_FACTOR = 0.30` with interpolated camera UV wrapping), lightweight 2D point lighting in WGSL (player aura, pale-yellow uncollected Moon glow, `ts_main` tile 6 lamps, and Tiled `<objectgroup>` `light` objects), and selectable retro post-processing shaders (`Shader: PSX / CRT / OFF` in Settings): classic PlayStation 1 (PSX) 15-bit RGB555 quantization with 4x4 Bayer dithering and soft scanlines, an aggressive CRT mode with gentle screen curvature, RGB chromatic aberration, strong 288-row scanlines, vertical RGB phosphor mask, 12-bit dithering, and deeper vignette, or OFF for crisp raw pixel art (with 2D point lighting active during gameplay).
- Sub-stepped discrete AABB collision detection and merged horizontal collider generation to prevent ghost vertex snagging.
- Custom rendering pipeline built on `wgpu`, supporting Vulkan, DirectX 12, Metal, and OpenGL.
- Disk-and-embedded audio subsystem powered by `rodio 0.23.0` (`wav`/`vorbis`), supporting looping menu/level music via `Decoder::new_looped` with exact-position pause/resume, 14 `SfxEvent` cues backed by 12 cached `.wav` files (with `CratePush` -> `CrateDash` on a 280 ms cooldown and `NoteOpen` -> `MenuConfirm` fallbacks), independent `Music Volume` / `SFX Volume` sliders (0-100%), and silent headless fallback.
- Interactive in-world notes (`NoteObject`) parsed from Tiled `<objectgroup>` layers and checkpoints: `[W]` prompts appear above nearby notes and checkpoints; pressing `W` or `Up` opens notes while cleanly pausing simulation (supporting optional `assets/ui/note_paper.png` override) or saves the checkpoint position, active Witch/Beast form, and multi-room world snapshot (collected Moons and pushable crate states) while always playing the checkpoint save chime and displaying a rising, fading `"Saved"` popup above the checkpoint in the `Overlay` phase.
- Standalone single-executable distribution via `include_dir`: all `assets/` are compiled directly into the binary with optional local disk override support and `settings.cfg` stored alongside the executable.
- Fixed-timestep physics simulation with configurable tick rates (30 Hz to 300 Hz) and sub-frame interpolation, alongside dynamic timestep mode.
- Full keyboard navigation across Main, Settings, Pause, and Level Complete screens.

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

## Testing and Code Quality

The project enforces strict code quality and unit test coverage adhering to the 1-test-per-file standard:

```bash
# Run all 90 unit tests (engine: 10, game: 8, map: 12, menu: 13, physics: 5, player: 42)
cargo test

# Run strict linter checks
cargo clippy --all-targets -- -D warnings

# Verify compilation
cargo check
```

## Documentation

Comprehensive project documentation is organized into dedicated guides:

- [Player Manual and Controls](docs/user/manual.md): Gameplay mechanics, complete keyboard control mapping, and in-game settings.
- [Technical and API Documentation](docs/tech/architecture.md): Automated code documentation (rustdoc), architectural design, and subsystem reference.
- [Build and Deployment Guide](docs/deploy/build_and_release.md): Prerequisites, build steps, test execution, and CI/CD release workflow.

## Community and Policies

- [Contributing Guidelines](CONTRIBUTING.md): Coding standards, testing requirements, and pull request procedures.
- [Security Policy](SECURITY.md): Vulnerability reporting and disclosure guidelines.

## License and Credits

This project is licensed under the GNU General Public License v3.0. See [LICENSE](LICENSE) for details and [CREDITS.txt](CREDITS.txt) for third-party audio attributions.
