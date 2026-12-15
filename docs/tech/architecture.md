# Witch's Trial Technical Architecture and API Reference

Witch's Trial is a 2D retro-style precision platformer engine built from scratch in Rust using `wgpu` for hardware-accelerated graphics and `winit` for window and event handling.

## Architectural Overview

The engine is structured into six modular subsystems:

```
+-------------------------------------------------------------------+
|                            main.rs                                |
|         (winit ApplicationHandler, Main Loop, Mode Switching)     |
+-------------------------------------------------------------------+
       |                                              |
       v                                              v
+-----------------------+                    +----------------------+
|        menu           |                    |         game         |
|  (UI State Machine,   |                    | (Gameplay Director,  |
|   Settings, Screens)  |                    |  Camera, Diagnostics)|
+-----------------------+                    +----------------------+
       |                                              |
       |                   +--------------------------+
       |                   |                          |
       v                   v                          v
+-------------------------------+             +---------------------+
|            player             |             |         map         |
| (Kinematics, FSM Controller,  |             | (TMX Parser, Tiles, |
|  Sub-Stepped AABB Collisions) |             |  Merged Colliders)  |
+-------------------------------+             +---------------------+
       |                                              |
       +--------------------+    +--------------------+
                            |    |
                            v    v
                  +-----------------------+
                  |        physics        |
                  |  (AABB Intersections, |
                  |   Pushable Crates)    |
                  +-----------------------+
                            |
                            v
                  +-----------------------+
                  |        engine         |
                  | (Renderer, PSX Shader,|
                  |  Input, Timers, Fonts)|
                  +-----------------------+
```

### Subsystems Breakdown

1. `engine`:
   - `renderer/` (`mod.rs`, `types.rs`, `pipeline.rs`, `draw.rs`): Hardware-accelerated 2D quad and textured sprite batch renderer built on `wgpu`. Defines `WORLD_VIEWPORT_SIZE` (`512x288`, 16:9) and `UI_VIEWPORT_SIZE` (`640x360`, 16:9), preserves strict `16:9` aspect ratio with centered letterbox/pillarbox viewports (`compute_aspect_viewport`) across non-16:9 windows while filling `1280x720` and `1920x1080` at 100%, uses a dedicated pre-uploaded `640x360` UI camera bind group alongside lazy `camera_buffer` uploads (`should_upload_camera_uniform`), supports a three-phase batching pipeline (`RenderPhase::World -> Overlay -> Ui`) with per-frame `FrameCompositePlan` selection (`choose_composite_plan`) and a secondary `16:9` `compositor_scene_texture` (`compositor_view`) target, acquires the swapchain frame before writing `vertex_buffer`, handles full `CurrentSurfaceTexture` recovery (`Outdated`/`Lost`/`Timeout`/`Occluded`), measures bitmap strings via `measure_debug_text`, and polls non-blockingly (`wgpu::PollType::Poll`).
   - `PsxUniforms`, `LightUniforms`, `PointLight`, `ShaderMode` (`Psx`, `Crt`, `Off`), & `psx_post.wgsl`: Fullscreen post-processing and lightweight 2D point lighting pass rendered strictly inside the active `16:9` content rectangle (`MAX_LIGHTS = 32`, `binding(3)`). Evaluates smooth boosted linear-quadratic falloff point lights (`LIGHT_BRIGHTNESS_BOOST = 1.25`, clamped at `LIGHT_MAX_ACCUM = 1.45`) on top of a dark cool ambient base (`[0.22, 0.23, 0.28]`) before applying `PSX` (15-bit RGB555, 4x4 Bayer dithering, soft scanlines, subtle vignette) or aggressive `CRT` (0.065 barrel curvature with black outer bounds, RGB chromatic aberration, strong scanlines, 3-pixel vertical RGB phosphor mask, 12-bit quantization + boosted dithering, contrast lift, and deeper vignette) so light-to-shadow gradients dither authentically. Normal gameplay without overlays executes a single combined post pass (`SinglePostPass`) without touching `compositor_view`; when full-brightness `Overlay` batches (open notes, Pause/Settings menus, or F3 world overlays) coexist with active lighting and `PSX`/`CRT`, `SplitLightingAndShader` runs lighting into `compositor_view` via static `lighting_only_bind_group`, blends `Overlay` batches at 100% brightness onto `compositor_view`, and presents through `PSX`/`CRT` via `shader_only_bind_group` (using static `disabled_light_uniform_buffer`), while raw `Ui` (`[F3 DEBUG]` HUD text) draws crisp on top of the swapchain. `select_visible_lights` culls off-screen lights and caps to `MAX_LIGHTS` while preserving index `0` (player aura); `set_world_lights` skips redundant GPU writes while lighting stays disabled.
   - `AudioSystem`: Disk-and-embedded audio engine built on `rodio 0.23.0` (`wav`/`vorbis`), streaming looping music (`Menu`, `Level`) via `Decoder::new_looped` with exact-position pause/resume (`play_music` resumes an already active track in place without restarting the stream, synced centrally via `App::sync_music`), supporting 14 `SfxEvent` cues backed by 12 cached `.wav` files (with `CratePush` -> `CrateDash` on a 280 ms cooldown and `NoteOpen` -> `MenuConfirm` fallbacks), preventing retry/log spam on missing tracks, and falling back silently when no audio hardware is present.
   - `assets` & `build.rs`: Hybrid resource loader powered by `include_dir`, embedding the entire `assets/` tree into the binary while checking disk overrides relative to CWD and executable location first (`build.rs` emits `cargo:rerun-if-changed=assets`).
   - `InputState`: Bitmask-driven keyboard state tracking single-frame edges, continuous presses, full WASD-to-Arrow parity (`KeyW`/`ArrowUp -> [Up, Interact]`, `KeyS`/`ArrowDown -> [Down]`, `KeyA`/`ArrowLeft -> [Left]`, `KeyD`/`ArrowRight -> [Right]`), and full key clear on focus loss (`clear_all`).
   - `TimeAccumulator`: Fixed-timestep accumulator with non-positive frequency guards ensuring deterministic physics simulation at configurable frequencies (and safely resetting in Menu, Pause, and Dynamic mode).
   - `FrameLimiter`: Deadline-scheduled frame rate limiter (`next_deadline`) with adaptive OS sleep margin (`4 ms` initial on Windows, `2 ms` elsewhere, dynamically raised on timer overshoot up to an `18 ms` cap via `update_sleep_margin`), skipping `std::thread::sleep` when remaining time is within `sleep_margin + 1 ms` (`sleep_duration_before_spin`) so high caps (e.g. 240/300 FPS) hit exact cadence while low caps (30/60 FPS) save CPU.
   - Window & Focus Handling (`main.rs`): Keeps windows at `WindowLevel::Normal`, implements Windows Borderless mode via undecorated monitor-sized windows instead of `Fullscreen::Borderless` so `Alt+Tab` never gets blocked by `HWND_TOPMOST`, restores saved or centered `Windowed` positions, releases and minimizes `Exclusive` fullscreen on focus loss (restoring on refocus), and throttles unfocused background ticks with a `16 ms` sleep.
   - `Texture`: Minimal GPU texture handle (`id`, `bind_group`) loaded via `assets::load_bytes`.
   - `DebugFont`: Built-in bitmap font generator for diagnostic overlays and HUD telemetry.

2. `game/` (`mod.rs`, `render.rs`, `interact.rs`, `npc.rs`):
   - Coordinates active map data, player entity, pushable crates, animated Cat NPCs (`CatNpc`, `CatSpriteSheet`, `assets/npc/ss_cat.png`, `assets/npc/cat_lines.cfg`), `512x288` world camera tracking with safe clamping and small-map centering (`compute_clamped_camera_target`), repeating parallax background (`BG_TILE_SIZE = 64.0`, `BG_PARALLAX_FACTOR = 0.30`, `compute_bg_uv` with `[0, 1)` UV wrapping driven by interpolated camera coordinates), dynamic 2D point lights (player aura prioritized at slot `0` with radius `84` / intensity `1.0` and Witch/Beast tint, uncollected Moon pale-yellow glow `MOON_LIGHT_COLOR = [1.0, 0.96, 0.62]` with radius `76` / intensity `1.15`, and static map lamps with default radius `148` / intensity `1.4`), dynamic rendering of uncollected `Moon` items (`local_id == 1`) and active `PushableBox` crates (`local_id == 10`) directly from `TmxMap::functional_tileset()` (`ts_main.png`, with safe quad fallback when headless), interactive notes (`active_note`, `nearby_note`, `render_note_overlay` fitted to `408x228` in `512x288` and drawn in `RenderPhase::Overlay` at 100% brightness through `PSX`/`CRT`), floating checkpoint `"Saved"` popups (`SavedPopup`, `SAVED_POPUP_DURATION = 1.5s`, `saved_popups`, `render_saved_popups` in `RenderPhase::Overlay`), floating Cat NPC speech text (`render_cat_speech_overlays` in `RenderPhase::Overlay`), post-movement refreshed `[W]` prompts for notes/doors/checkpoints/cats (`refresh_nearby_targets`, `draw_interact_badge`), F3 world debug overlays (`render_debug_world_overlays` in `RenderPhase::Overlay` with colliders, cyan `DoorObject` boxes, and yellow map light center markers in `512x288`), and compact F3 HUD diagnostics (`render_debug_hud` in `RenderPhase::Ui` using `measure_debug_text` at `0.60` scale in `640x360` UI space).
   - Manages level lifecycle and multi-room transitions: `PendingMapTransition` (`Door`, `CheckpointMap`, `FullRestart`) processed by `App` so `Game::update` remains 100% headless; per-room `RoomWorldState` map (`room_states`) preserving collected Moons and crate states across door transitions; multi-room `checkpoint_room_states` + `checkpoint_map_path` restoring exact world state across rooms on death respawn (`reset_level`); hold-`R` full level restart (`full_restart`) clearing all room states and returning to `entry_map_path`; bottom pit death; victory exit trigger; and blackout fade transitions.
   - Updates Cat NPCs, crates (`PushableBox::update_all`), and player (`Player::update`) in deterministic order.
   - Separates rendering into three phases: `World` (lit scene + Cat NPCs + PSX/CRT), `Overlay` (full-brightness open notes, checkpoint `"Saved"` popups, Cat NPC speech text, Pause/Pause-Settings menus, and F3 world boxes routed through PSX/CRT), and `Ui` (sharp `[F3 DEBUG]` HUD panel drawn directly on the swapchain).

3. `player/` (`mod.rs`, `movement.rs`, `animation.rs`, `sprites.rs`, `collision.rs`, `crate_collision.rs`, `render.rs`, `state.rs`, `kinematics.rs`):
   - Kinematic controller (`movement.rs`) implementing an experimental grounded charge jump (`JUMP_CHARGE_MAX_TIME = 0.35s`, `JUMP_CHARGE_MIN_RATIO = 0.55`, `JUMP_CHARGE_GROUND_FRICTION = 900.0`, `JUMP_CHARGE_ICE_FRICTION = 180.0`, `is_charging_jump`, `jump_charge_timer`, `should_use_charge_slide`, `launch_charged_jump`, `is_standing_on_one_way`: holding `Space` smoothly decelerates horizontal speed in a `JumpPrep` crouch slide without instant stopping, allows `A`/`D` facing aim without ground acceleration, cancels cleanly on `Shift` dash or ground loss, allows `S + Space` one-way drop-through, launches on release at `55%-100%` of max impulse with constant ascending gravity `1200 px/s^2` while preserving remaining slide velocity on neutral release and preserving faster same-direction dash/bhop/ice momentum or granting directional run launch speed on `A`/`D`, while wall-jumps and coyote-time air jumps stay immediate), coyote time, jump buffering, wall sliding, single wall-jump limit against the same wall, and air dashing with `DASH_FREEZE_DURATION = 0.15s` (150 ms mid-air freeze before launch).
   - Data-driven animation controller (`state.rs` + `sprites.rs` + `animation.rs`, 10-state `PlayerState` FSM using exhaustive `match`: `Idle`, `Walk`, `Run`, `Push`, `JumpPrep`, `Jump`, `Fall`, `WallSlide`, `DashFreeze`, `Dash`) loading 9 horizontal PNG strips from `assets/player/witch/` (`idle.png`, `walk.png`, `run.png`, `crouch.png`, `jump.png`, `fall.png`, `dash.png`, `slide.png`, `push.png`; `36x36` px cells scaled to `40x40` px), optional untinted overrides from `assets/player/beast/`, and configurable frame durations from `anim.cfg` (`AnimTimings::parse_from_str`, defaults: `idle=2.40,0.15`, `run=0.048`, `crouch=0.06`, `slide=0.15`, `dash_freeze=0.075,0.075`, with legacy `jumpprep`/`wallslide` aliases). Automatically computes `frame_count`, `has_left_row`, and per-cell opaque bounds via `analyze_strip_rgba` (zero hardcoded `CELL_BOUNDS`), keeps feet flush on the collider bottom and `Push`/`WallSlide` hands flush against crates/walls (`render.rs`, `compute_strip_uv` + `compute_sprite_render_rect`), mirrors row 0 automatically for 1-row strips or empty left cells (`idle2`), plays non-looping `DashFreeze` (`dash.png`: `dash1` -> `dash2`) followed by `Dash` holding `crouch.png`, and supports live disk overrides without recompiling.
   - Form transformation: supports Witch form and The Beast form with enhanced movement multipliers, wall sticking, and 2.0s damage i-frames with knockback on spike collision.
   - Collision resolution modules (`collision.rs` + `crate_collision.rs`) executing adaptive sub-stepped AABB checks against solid walls, one-way platforms, spikes, void pits, ice surfaces, and pushable crates with flush (`0.0 px` gap) chain pushing blocked by solid walls, `Void`, and `Spike` colliders.

4. `physics/` (`mod.rs`, `pushable.rs`):
   - `AABB`: Lightweight Axis-Aligned Bounding Box geometry primitives with intersection detection (`overlaps`) and proximity testing (`touches`).
   - `PushableBox`: 2D physics entity with gravity, terminal velocity, ground friction (500.0 px/s^2), ice friction (110.0 px/s^2), sub-stepping, front-to-back directional `update_all` sorting for flush (`0.0 px`) crate contact, treating `Void` and `Spike` tiles identically to `Solid` blocks horizontally and vertically, and realistic slide deceleration.

5. `map/` (`mod.rs`, `parser.rs`, `notes.rs`, `lights.rs`, `doors.rs`, `levels.rs`):
   - Custom XML/CSV parser (`parser.rs`) for Tiled TMX maps (`demo.tmx`, `secret.tmx`) and `.tsx` tileset files loaded via `assets::load_string`, guarded against zero map dimensions and tile grid sizes.
   - Fully data-driven `.tsx` and embedded `<tileset>` resolution (`TilesetMapping`, `TsxMetadata`, `parse_tsx_metadata`, `resolve_asset_relative_path`, `LoadedTileset`, `resolve_loaded_tileset`, `TmxMap::functional_tileset`) loading arbitrary tilesets (including `ts_castle`, `ts_castle_extra`, `ts_bricks`, `ts_prototype`, and `ts_main`) into `TmxMap::tilesets` with per-tile `tileset_idx` references. Only `ts_main` (`is_functional == true`) decodes logical colliders/interactives (`2` Cat NPC spawn, `4` Door marker, etc.) and stays hidden outside `F3` debug mode (while `Game::render_world` dynamically renders unactivated `Moon` items from `local_id == 1` and active `PushableBox` crates from `local_id == 10` using `functional_tileset()`); all decorative tilesets render in exact TMX layer order.
   - Horizontal collider merging algorithm combining adjacent solid tiles, platforms, and ice surfaces into consolidated AABB bars.
   - Decodes tile rotation flags (horizontal flip, vertical flip, diagonal flip) and transforms rotated spike hitboxes.
   - Parses interactive note objects (`notes.rs`, `NoteObject`) via `extract_note_objects` (decoding XML entities, resolving Tile Object visuals against `LoadedTileset`, and converting bottom-left Y coordinates) and wraps display lines with `wrap_note_text`.
   - Parses inter-room door objects (`doors.rs`, `DoorObject`) via `extract_door_objects` (`Class = door` / `type = door` / `door*` name, rectangle and Tile Object coordinates, `door_id`, normalized `target_map`, optional `target_door`) and campaign configuration (`levels.rs`, `LevelConfig`) from `assets/maps/levels.cfg` (`start`, `next.<map>`).
   - Parses static 2D point lights (`lights.rs`, `TmxMap::lights`) from `ts_main` tile 6 (default warm lamp, hidden outside `F3`) and Tiled `<objectgroup>` `light` objects (`extract_light_objects`) with optional `radius`, `intensity`, and `#RRGGBB`/`#AARRGGBB` hex `color` properties.

6. `menu/` (`mod.rs`, `types.rs`, `render.rs`):
   - Keyboard-driven UI rendered in `UI_VIEWPORT_SIZE` (`640x360`), supporting Main (`PLAY`, `SETTINGS`, `EXIT`), Settings, Pause, and Level Complete (`NEXT LEVEL` when configured in `levels.cfg`, `PLAY AGAIN`, `MAIN MENU`) screens via shared layout and row helpers.
   - Launches the campaign starting map from `LevelConfig` directly on `PLAY` (overridable via hidden developer CLI `--map` / `-m` flag in `main.rs`).
   - Handles real-time adjustments of window mode, VSync, target FPS lock, timestep simulation modes, auto-bhop toggles, shader mode (`PSX`, `CRT`, `OFF`), Music/SFX volume sliders, and GPU backend selection.
   - Persistent settings storage via `settings.cfg` resolved alongside the executable (`settings_file_path()`), logging warnings on I/O errors.

---

## Simulation and Rendering Loop

The application loop decouples physics simulation from graphics rendering:

### Fixed-Timestep Physics with Sub-Frame Interpolation
- The physics engine runs at a fixed tick rate (configurable between 30 Hz and 300 Hz, default 60 Hz).
- Accumulator logic (`TimeAccumulator`) gathers real elapsed time each frame and executes discrete simulation steps (`game.update(dt, input)`).
- Before each physics tick, previous player position (`player.prev_pos`), crate positions (`krate.prev_pos`), and previous camera position (`game.prev_camera_pos`) are recorded.
- During rendering, the sub-frame fraction `alpha = accumulator / fixed_dt` is computed:
  ```rust
  let render_pos = prev_pos.lerp(pos, alpha);
  ```
- This ensures fluid visuals on high refresh rate monitors (120 Hz, 144 Hz, 240 Hz) without compromising deterministic gameplay.

### Dynamic Timestep Mode
- Alternatively, players can select `Dynamic` mode where physics steps use frame delta time directly (`dt = frame_duration.min(0.05)`), passing `alpha = 1.0` to rendering.

---

## Collision Detection and Resolution Pipeline

### Adaptive Sub-Stepping
To prevent high-speed tunneling through obstacles at lower simulation frequencies (e.g. during a 600 px/s dash at 30 Hz), movement is divided into safe sub-steps:
1. Maximum axis displacement is calculated: `max_displacement = max(|vel.x| * dt, |vel.y| * dt)`.
2. Safe threshold is 8.0 pixels per sub-step: `steps = max(1, ceil(max_displacement / 8.0))`.
3. In each sub-step of duration `sub_dt = dt / steps`:
   - Hazard pre-check: verify player hurtbox against hazard tiles.
   - Horizontal movement: displace `pos.x += vel.x * sub_dt`, resolve overlaps against solid colliders, zero `vel.x` on contact.
   - Pushable crates: resolve horizontal contact with crates, calculate overlap penetration to prevent double-movement, push contiguous crate chains, and apply slide velocity.
   - Vertical movement: displace `pos.y += vel.y * sub_dt`, resolve overlaps against solid colliders, zero `vel.y` and set `grounded = true` on floor contact.
   - One-way platforms: test downward pass-through based on position at sub-step start.
   - Hazard post-check: verify player hurtbox against hazard tiles.

### Merged Horizontal Colliders
Adjacent solid wall tiles (ID 8), one-way platform tiles (ID 9), and ice tiles (ID 11) within the same row are merged into single widened AABB colliders during map loading:
- Eliminates "ghost vertex snagging" where entities catch on internal tile boundaries.
- Reduces collision check complexity by 70-85% compared to checking individual 32x32 tiles.
- Visual tiles remain strictly 32x32 individual quads to preserve correct texture tiling without distortion.

---

## Automated API Documentation

Witch's Trial utilizes Rust's native automated documentation tool, `rustdoc`. All modules, structs, enums, functions, and internal methods are parsed directly from source annotations.

### Generating Interactive HTML Documentation

To build and open the interactive documentation in your default browser:

```bash
cargo doc --document-private-items --no-deps --open
```

The generated documentation is located at `target/doc/witchs_trial/index.html` and provides full-text search, type signatures, trait implementations, and direct source code links. The standalone project passes 90 headless unit tests across all subsystems (engine: 10, game: 8, map: 12, menu: 13, physics: 5, player: 42).
