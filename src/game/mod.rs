//! Gameplay coordinator managing map state, doors, room persistence, NPCs, and 512x288 camera.

mod interact;
pub mod npc;
mod render;

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};
use glam::Vec2;
use crate::engine::{InputState, Key, SfxEvent, Texture, WORLD_VIEWPORT_SIZE, WgpuRenderer};
use crate::map::{InteractiveKind, TmxMap, normalize_map_path};
use crate::physics::{AABB, PushableBox};
use crate::player::{Player, PlayerForm, PlayerState};
use npc::{CatNpc, CatSpriteSheet, load_cat_lines, load_optional_cat_sprite};

// Saved physics state for one pushable crate captured in a room state snapshot
#[derive(Debug, Clone)]
pub struct CrateSnapshot {
    pub pos: Vec2,
    pub vel: Vec2,
    pub grounded: bool,
    pub on_ice: bool,
    pub active: bool,
}

// Saved world state (interactive flags and crate states) for a single room or checkpoint
#[derive(Debug, Clone)]
pub struct RoomWorldState {
    pub interactive_activated: Vec<bool>,
    pub crates: Vec<CrateSnapshot>,
}

// Duration in seconds for floating "Saved" checkpoint confirmation popup
pub const SAVED_POPUP_DURATION: f32 = 1.5;

// Floating world-space "Saved" notification anchored above an activated checkpoint
#[derive(Debug, Clone, PartialEq)]
pub struct SavedPopup {
    pub pos: Vec2,
    pub size: Vec2,
    pub timer: f32,
    pub duration: f32,
}

// Deferred map load request processed by App with GPU renderer access
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingMapTransition {
    Door {
        target_map: String,
        target_door: String,
    },
    CheckpointMap {
        target_map: String,
    },
    FullRestart {
        target_map: String,
    },
}

pub struct Game {
    pub map: TmxMap,
    pub entry_map_path: String,
    pub current_map_path: String,
    pub room_states: HashMap<String, RoomWorldState>,
    pub checkpoint_map_path: String,
    pub checkpoint_room_states: HashMap<String, RoomWorldState>,
    pub checkpoint_snapshot: RoomWorldState,
    pub pending_map_transition: Option<PendingMapTransition>,
    pending_door_fade: Option<(String, String)>,
    pub player: Player,
    pub crates: Vec<PushableBox>,
    pub cats: Vec<CatNpc>,
    pub cat_sprite: Option<CatSpriteSheet>,
    pub cat_lines: Vec<String>,
    rng_state: u64,
    pub bg_texture: Option<Texture>,
    pub camera_pos: Vec2,
    pub prev_camera_pos: Vec2,
    pub viewport_size: Vec2,
    pub fade_alpha: f32,
    pub debug_mode: bool,
    pub fps: u32,
    pub frame_time_ms: f32,
    frame_counter: u32,
    fps_timer: f32,
    pub current_window_mode: String,
    pub step_hz: f32,
    pub level_time: f32,
    pub deaths_count: u32,
    pub level_finished: bool,
    pub active_backend_name: String,
    pub timestep_mode_name: String,
    pub auto_bhop: bool,
    pub r_hold_reset_done: bool,
    death_counted: bool,
    pub active_note: Option<usize>,
    pub nearby_note: Option<usize>,
    pub nearby_door: Option<usize>,
    pub nearby_checkpoint: Option<usize>,
    pub nearby_cat: Option<usize>,
    pub saved_popups: Vec<SavedPopup>,
    pub note_paper_texture: Option<Texture>,
}

//------------[Clamp camera target to map bounds or center maps smaller than viewport]-------------------
pub(crate) fn compute_clamped_camera_target(
    player_center: Vec2,
    viewport_size: Vec2,
    map_pixel_size: Vec2,
) -> Vec2 {
    let target = player_center - viewport_size * 0.5;
    let cam_x = if map_pixel_size.x <= viewport_size.x {
        (map_pixel_size.x - viewport_size.x) * 0.5
    } else {
        target.x.clamp(0.0, map_pixel_size.x - viewport_size.x)
    };
    let cam_y = if map_pixel_size.y <= viewport_size.y {
        (map_pixel_size.y - viewport_size.y) * 0.5
    } else {
        target.y.clamp(0.0, map_pixel_size.y - viewport_size.y)
    };
    Vec2::new(cam_x, cam_y)
}

//------------[Generate non-zero initial PRNG seed from system clock]-------------------
fn seed_from_clock() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0xCAFE_BABE_1234_5678);
    if nanos == 0 {
        0x9E37_79B9_7F4A_7C15
    } else {
        nanos
    }
}

impl Game {
    //------------[Create game instance and load initial map]-------------------
    pub fn new(map_path: &str, renderer: &WgpuRenderer) -> Result<Self, String> {
        let norm_path = normalize_map_path(map_path);
        let map = TmxMap::load_from_file(&norm_path, renderer)?;
        let player = Player::new(map.initial_spawn_pos, renderer)?;
        let bg_texture = Texture::from_file(
            &renderer.device,
            &renderer.queue,
            "assets/backgrounds/bg.png",
            &renderer.texture_bind_group_layout,
        )?;
        let note_paper_texture = Self::load_optional_note_texture(renderer);
        let cat_sprite = load_optional_cat_sprite(renderer);
        let cat_lines = load_cat_lines();

        let crates: Vec<PushableBox> = map
            .crate_spawns
            .iter()
            .map(|&pos| PushableBox::new(pos))
            .collect();
        let cats: Vec<CatNpc> = map.cat_spawns.iter().map(|&pos| CatNpc::new(pos)).collect();
        let checkpoint_snapshot = Self::build_world_snapshot(&map, &crates);
        let mut checkpoint_room_states = HashMap::new();
        checkpoint_room_states.insert(norm_path.clone(), checkpoint_snapshot.clone());

        let mut game = Self {
            map,
            entry_map_path: norm_path.clone(),
            current_map_path: norm_path.clone(),
            room_states: HashMap::new(),
            checkpoint_map_path: norm_path,
            checkpoint_room_states,
            checkpoint_snapshot,
            pending_map_transition: None,
            pending_door_fade: None,
            player,
            crates,
            cats,
            cat_sprite,
            cat_lines,
            rng_state: seed_from_clock(),
            bg_texture: Some(bg_texture),
            camera_pos: Vec2::ZERO,
            prev_camera_pos: Vec2::ZERO,
            viewport_size: WORLD_VIEWPORT_SIZE,
            fade_alpha: 0.0,
            debug_mode: false,
            fps: 60,
            frame_time_ms: 16.6,
            frame_counter: 0,
            fps_timer: 0.0,
            current_window_mode: "Windowed (1280x720)".to_string(),
            step_hz: 60.0,
            level_time: 0.0,
            deaths_count: 0,
            level_finished: false,
            active_backend_name: renderer.active_backend_name.clone(),
            timestep_mode_name: "Dynamic".to_string(),
            auto_bhop: true,
            r_hold_reset_done: false,
            death_counted: false,
            active_note: None,
            nearby_note: None,
            nearby_door: None,
            nearby_checkpoint: None,
            nearby_cat: None,
            saved_popups: Vec::new(),
            note_paper_texture,
        };
        game.snap_camera_to_player();
        Ok(game)
    }

    //------------[Create headless game instance with explicit map path for unit tests]-------------------
    #[cfg(test)]
    pub(crate) fn new_headless_with_path(map: TmxMap, map_path: &str) -> Self {
        let norm_path = normalize_map_path(map_path);
        let player = Player::new_headless(map.initial_spawn_pos);
        let crates: Vec<PushableBox> = map
            .crate_spawns
            .iter()
            .map(|&pos| PushableBox::new(pos))
            .collect();
        let cats: Vec<CatNpc> = map.cat_spawns.iter().map(|&pos| CatNpc::new(pos)).collect();
        let checkpoint_snapshot = Self::build_world_snapshot(&map, &crates);
        let mut checkpoint_room_states = HashMap::new();
        checkpoint_room_states.insert(norm_path.clone(), checkpoint_snapshot.clone());

        let mut game = Self {
            map,
            entry_map_path: norm_path.clone(),
            current_map_path: norm_path.clone(),
            room_states: HashMap::new(),
            checkpoint_map_path: norm_path,
            checkpoint_room_states,
            checkpoint_snapshot,
            pending_map_transition: None,
            pending_door_fade: None,
            player,
            crates,
            cats,
            cat_sprite: None,
            cat_lines: load_cat_lines(),
            rng_state: 0x5EED_CAFE_1234_5678,
            bg_texture: None,
            camera_pos: Vec2::ZERO,
            prev_camera_pos: Vec2::ZERO,
            viewport_size: WORLD_VIEWPORT_SIZE,
            fade_alpha: 0.0,
            debug_mode: false,
            fps: 60,
            frame_time_ms: 16.6,
            frame_counter: 0,
            fps_timer: 0.0,
            current_window_mode: "Windowed (1280x720)".to_string(),
            step_hz: 60.0,
            level_time: 0.0,
            deaths_count: 0,
            level_finished: false,
            active_backend_name: "Headless".to_string(),
            timestep_mode_name: "Fixed (60 Hz)".to_string(),
            auto_bhop: true,
            r_hold_reset_done: false,
            death_counted: false,
            active_note: None,
            nearby_note: None,
            nearby_door: None,
            nearby_checkpoint: None,
            nearby_cat: None,
            saved_popups: Vec::new(),
            note_paper_texture: None,
        };
        game.snap_camera_to_player();
        game
    }

    //------------[Create headless game instance for unit tests without GPU resources]-------------------
    #[cfg(test)]
    pub(crate) fn new_headless(map: TmxMap) -> Self {
        Self::new_headless_with_path(map, "assets/maps/headless.tmx")
    }

    //------------[Build world snapshot from current interactive flags and pushable crates]-------------------
    fn build_world_snapshot(map: &TmxMap, crates: &[PushableBox]) -> RoomWorldState {
        let interactive_activated = map.interactives.iter().map(|item| item.activated).collect();
        let crates = crates
            .iter()
            .map(|krate| CrateSnapshot {
                pos: krate.pos,
                vel: krate.vel,
                grounded: krate.grounded,
                on_ice: krate.on_ice,
                active: krate.active,
            })
            .collect();
        RoomWorldState {
            interactive_activated,
            crates,
        }
    }

    //------------[Apply a saved RoomWorldState snapshot onto active map interactives and crates]-------------------
    fn apply_world_snapshot(&mut self, snapshot: &RoomWorldState) {
        for (item, &was_activated) in self
            .map
            .interactives
            .iter_mut()
            .zip(snapshot.interactive_activated.iter())
        {
            item.activated = was_activated;
        }

        for (krate, snap) in self.crates.iter_mut().zip(snapshot.crates.iter()) {
            krate.pos = snap.pos;
            krate.prev_pos = snap.pos;
            krate.vel = snap.vel;
            krate.grounded = snap.grounded;
            krate.on_ice = snap.on_ice;
            krate.active = snap.active;
        }
    }

    //------------[Restore map interactive flags and pushable crates from checkpoint snapshot]-------------------
    fn restore_world_snapshot(&mut self) {
        let snap = self.checkpoint_snapshot.clone();
        self.apply_world_snapshot(&snap);
    }

    //------------[Compute current map dimensions in world pixels]-------------------
    fn map_pixel_size(&self) -> Vec2 {
        Vec2::new(self.map.width as f32, self.map.height as f32) * self.map.tile_size
    }

    //------------[Sync previous positions to current ones while frozen or transitioning]-------------------
    pub(super) fn freeze_previous_positions(&mut self) {
        self.prev_camera_pos = self.camera_pos;
        self.player.prev_pos = self.player.pos;
        for krate in &mut self.crates {
            krate.prev_pos = krate.pos;
        }
    }

    //------------[Snap camera immediately onto player position]-------------------
    pub fn snap_camera_to_player(&mut self) {
        let player_center = self.player.pos + self.player.size * 0.5;
        self.camera_pos =
            compute_clamped_camera_target(player_center, self.viewport_size, self.map_pixel_size());
        self.prev_camera_pos = self.camera_pos;
    }

    //------------[Rebuild dynamic crate and NPC lists from the active TmxMap]-------------------
    fn spawn_room_entities(&mut self) {
        self.crates = self
            .map
            .crate_spawns
            .iter()
            .map(|&pos| PushableBox::new(pos))
            .collect();
        self.cats = self
            .map
            .cat_spawns
            .iter()
            .map(|&pos| CatNpc::new(pos))
            .collect();
    }

    //------------[Clear transient interaction prompts, saved popups, and active note state]-------------------
    fn clear_interaction_state(&mut self) {
        self.active_note = None;
        self.nearby_note = None;
        self.nearby_door = None;
        self.nearby_checkpoint = None;
        self.nearby_cat = None;
        self.saved_popups.clear();
    }

    //------------[Spawn or refresh floating Saved popup above an activated checkpoint]-------------------
    fn spawn_or_refresh_saved_popup(&mut self, pos: Vec2, size: Vec2) {
        // Refresh existing popup when re-saving at the same checkpoint instead of stacking duplicates
        if let Some(existing) = self
            .saved_popups
            .iter_mut()
            .find(|popup| (popup.pos - pos).length_squared() < 1.0)
        {
            existing.size = size;
            existing.timer = SAVED_POPUP_DURATION;
            existing.duration = SAVED_POPUP_DURATION;
            return;
        }
        self.saved_popups.push(SavedPopup {
            pos,
            size,
            timer: SAVED_POPUP_DURATION,
            duration: SAVED_POPUP_DURATION,
        });
    }

    //------------[Advance floating Saved popup fade timers and prune expired entries]-------------------
    fn update_saved_popups(&mut self, dt: f32) {
        for popup in &mut self.saved_popups {
            popup.timer = (popup.timer - dt).max(0.0);
        }
        self.saved_popups.retain(|popup| popup.timer > 0.0);
    }

    //------------[Refresh nearby interactive target indices for W prompts and input priority]-------------------
    fn refresh_nearby_targets(&mut self, can_interact: bool) {
        if can_interact {
            self.nearby_note = self.find_nearby_note();
            self.nearby_door = self.find_nearby_door();
            self.nearby_checkpoint = self.find_nearby_checkpoint();
            self.nearby_cat = self.find_nearby_cat();
        } else {
            self.nearby_note = None;
            self.nearby_door = None;
            self.nearby_checkpoint = None;
            self.nearby_cat = None;
        }
    }

    //------------[Reset full level progress back to initial entry map and spawn]-------------------
    pub fn full_restart(&mut self) {
        self.room_states.clear();
        self.checkpoint_room_states.clear();
        self.pending_door_fade = None;
        self.checkpoint_map_path = self.entry_map_path.clone();

        // If player is inside a side room, defer reload of entry_map_path to App
        if self.current_map_path != self.entry_map_path {
            self.pending_map_transition = Some(PendingMapTransition::FullRestart {
                target_map: self.entry_map_path.clone(),
            });
            self.fade_alpha = 1.0;
            self.clear_interaction_state();
            return;
        }

        self.reset_current_map_as_entry();
    }

    //------------[Reset active entry map state, counters, and baseline snapshots in place]-------------------
    fn reset_current_map_as_entry(&mut self) {
        self.player.checkpoint_form = PlayerForm::Witch;
        self.player.checkpoint_pos = self.map.initial_spawn_pos;
        self.player.reset(self.map.initial_spawn_pos);
        for krate in &mut self.crates {
            krate.reset();
        }
        self.cats = self
            .map
            .cat_spawns
            .iter()
            .map(|&pos| CatNpc::new(pos))
            .collect();
        // Reset all collectible, checkpoint, and exit flags for a fresh run
        for item in &mut self.map.interactives {
            if matches!(
                item.kind,
                InteractiveKind::Moon | InteractiveKind::Checkpoint | InteractiveKind::LevelExit
            ) {
                item.activated = false;
            }
        }
        self.checkpoint_snapshot = Self::build_world_snapshot(&self.map, &self.crates);
        self.checkpoint_room_states.clear();
        self.checkpoint_room_states.insert(
            self.current_map_path.clone(),
            self.checkpoint_snapshot.clone(),
        );
        self.room_states.clear();
        self.snap_camera_to_player();
        self.fade_alpha = 0.0;
        self.level_time = 0.0;
        self.deaths_count = 0;
        self.player.jumps_count = 0;
        self.player.dashes_count = 0;
        self.level_finished = false;
        self.r_hold_reset_done = false;
        self.death_counted = false;
        self.pending_door_fade = None;
        self.pending_map_transition = None;
        self.clear_interaction_state();
    }

    //------------[Apply freshly loaded entry map after hold-R full restart from a side room]-------------------
    pub fn apply_full_restart_map(&mut self, new_map: TmxMap, map_path: String) {
        let norm_path = normalize_map_path(&map_path);
        self.map = new_map;
        self.entry_map_path = norm_path.clone();
        self.current_map_path = norm_path.clone();
        self.checkpoint_map_path = norm_path;
        self.spawn_room_entities();
        self.reset_current_map_as_entry();
        // Keep fade at 1.0 briefly so screen fades in smoothly once R is released
        self.fade_alpha = 1.0;
        self.r_hold_reset_done = true;
    }

    //------------[Apply target map loaded for a door transition while restoring saved room state]-------------------
    pub fn apply_door_transition(&mut self, new_map: TmxMap, target_map: String, target_door: &str) {
        let norm_target = normalize_map_path(&target_map);
        self.map = new_map;
        self.current_map_path = norm_target.clone();
        self.spawn_room_entities();

        // Restore previously saved interactive/crate state when revisiting a room
        if let Some(saved) = self.room_states.get(&norm_target).cloned() {
            self.apply_world_snapshot(&saved);
        }

        // Place player centered on matching target door with feet flush to bottom edge, or at spawn
        let spawn_pos = if !target_door.is_empty() {
            self.map
                .doors
                .iter()
                .find(|d| d.door_id == target_door)
                .map(|door| {
                    Vec2::new(
                        door.pos.x + (door.size.x - self.player.size.x) * 0.5,
                        door.pos.y + door.size.y - self.player.size.y,
                    )
                })
                .unwrap_or(self.map.initial_spawn_pos)
        } else {
            self.map.initial_spawn_pos
        };

        // Move player cleanly while preserving active form, checkpoint state, and run counters
        self.player.pos = spawn_pos;
        self.player.prev_pos = spawn_pos;
        self.player.vel = Vec2::ZERO;
        self.player.grounded = false;
        self.player.on_ice = false;
        self.player.ice_jump_active = false;
        self.player.state = PlayerState::Idle;
        self.player.dead = false;
        self.player.dash_freeze_timer = 0.0;
        self.player.dash_timer = 0.0;
        self.player.dash_buffer_timer = 0.0;
        self.player.jump_buffer_timer = 0.0;
        self.player.wall_jump_buffer_timer = 0.0;
        self.player.is_charging_jump = false;
        self.player.jump_charge_timer = 0.0;
        self.player.wall_slide_timer = 0.0;
        self.player.wall_jump_lock_timer = 0.0;
        self.player.knockback_lock_timer = 0.0;
        self.player.bhop_timer = 0.0;
        self.player.bhop_velocity = 0.0;
        self.player.is_bhopping = false;
        self.player.is_pushing_crate = false;
        self.player.can_dash = true;

        self.pending_door_fade = None;
        self.clear_interaction_state();
        self.freeze_previous_positions();
        self.snap_camera_to_player();
    }

    //------------[Apply checkpoint map loaded after dying in a different room]-------------------
    pub fn apply_checkpoint_map_transition(&mut self, new_map: TmxMap, target_map: String) {
        let norm_target = normalize_map_path(&target_map);
        self.map = new_map;
        self.current_map_path = norm_target;
        self.spawn_room_entities();
        self.room_states = self.checkpoint_room_states.clone();
        self.restore_world_snapshot();
        let respawn_pos = self.player.checkpoint_pos;
        self.player.reset(respawn_pos);
        self.death_counted = false;
        self.pending_door_fade = None;
        self.clear_interaction_state();
        self.freeze_previous_positions();
        self.snap_camera_to_player();
    }

    //------------[Load new campaign entry TMX map and reset full gameplay state]-------------------
    pub fn change_map(&mut self, map_path: &str, renderer: &WgpuRenderer) -> Result<(), String> {
        let norm_path = normalize_map_path(map_path);
        self.map = TmxMap::load_from_file(&norm_path, renderer)?;
        self.entry_map_path = norm_path.clone();
        self.current_map_path = norm_path.clone();
        self.checkpoint_map_path = norm_path;
        self.note_paper_texture = Self::load_optional_note_texture(renderer);
        self.cat_sprite = load_optional_cat_sprite(renderer);
        self.cat_lines = load_cat_lines();
        self.spawn_room_entities();
        self.reset_current_map_as_entry();
        Ok(())
    }

    //------------[Respawn player and restore saved world state at active checkpoint]-------------------
    pub fn reset_level(&mut self) {
        self.room_states = self.checkpoint_room_states.clone();
        self.pending_door_fade = None;

        // If the active checkpoint lives in another room, defer loading that map to App
        if self.checkpoint_map_path != self.current_map_path {
            self.pending_map_transition = Some(PendingMapTransition::CheckpointMap {
                target_map: self.checkpoint_map_path.clone(),
            });
            self.fade_alpha = 1.0;
            self.clear_interaction_state();
            return;
        }

        let respawn_pos = self.player.checkpoint_pos;
        self.player.reset(respawn_pos);
        self.restore_world_snapshot();
        self.snap_camera_to_player();
        self.death_counted = false;
        self.clear_interaction_state();
    }

    //------------[Update FPS and frame time telemetry]-------------------
    pub fn record_render_frame(&mut self, dt: f32) {
        if dt <= 0.0 || !dt.is_finite() {
            return;
        }
        self.frame_counter += 1;
        self.fps_timer += dt;
        if self.fps_timer >= 0.5 {
            self.fps = (self.frame_counter as f32 / self.fps_timer).round() as u32;
            self.frame_time_ms = if self.fps > 0 {
                1000.0 / self.fps as f32
            } else {
                0.0
            };
            self.frame_counter = 0;
            self.fps_timer = 0.0;
        }
    }

    //------------[Update blackout fade for door transitions, hold-R full restart, and death respawn]-------------------
    fn update_fade_and_respawn(&mut self, dt: f32, input: &InputState) {
        if let Some((target_map, target_door)) = self.pending_door_fade.clone() {
            self.fade_alpha = (self.fade_alpha + dt * 4.5).min(1.0);
            if self.fade_alpha >= 1.0 {
                // Persist current room state before leaving through the door
                let current_state = Self::build_world_snapshot(&self.map, &self.crates);
                self.room_states
                    .insert(self.current_map_path.clone(), current_state);
                self.pending_door_fade = None;
                self.pending_map_transition = Some(PendingMapTransition::Door {
                    target_map,
                    target_door,
                });
            }
            return;
        }

        if input.is_pressed(Key::Reset) {
            if !self.r_hold_reset_done {
                self.fade_alpha = (self.fade_alpha + dt * 2.5).min(1.0);
                if self.fade_alpha >= 1.0 {
                    // Holding R restarts the whole level from initial spawn
                    self.full_restart();
                    // Hold blackout until R is released so screen fades in once cleanly
                    self.fade_alpha = 1.0;
                    self.r_hold_reset_done = true;
                }
            }
        } else {
            self.r_hold_reset_done = false;
            if self.player.dead {
                self.fade_alpha = (self.fade_alpha + dt * 4.0).min(1.0);
                if self.fade_alpha >= 1.0 {
                    // Dying respawns at the last active checkpoint with saved world state
                    self.reset_level();
                }
            } else if self.fade_alpha > 0.0 && self.pending_map_transition.is_none() {
                self.fade_alpha = (self.fade_alpha - dt * 3.0).max(0.0);
            }
        }
    }

    //------------[Advance gameplay simulation, NPCs, doors, and physics by one step]-------------------
    pub fn update(&mut self, dt: f32, input: &InputState) {
        if input.is_just_pressed(Key::ToggleDebug) {
            self.debug_mode = !self.debug_mode;
        }

        // Freeze gameplay completely while reading an active note
        if self.active_note.is_some() {
            self.freeze_previous_positions();
            if input.is_just_pressed(Key::Interact)
                || input.is_just_pressed(Key::Confirm)
                || input.is_just_pressed(Key::Escape)
            {
                self.active_note = None;
                self.player.pending_sfx.push(SfxEvent::NoteOpen);
            }
            return;
        }

        // Update animated cat NPCs, speech fade timers, and floating checkpoint Saved popups
        let cat_frame_count = self
            .cat_sprite
            .as_ref()
            .map(|s| s.frame_count)
            .unwrap_or(15);
        for cat in &mut self.cats {
            cat.update(dt, cat_frame_count);
        }
        self.update_saved_popups(dt);

        // Track nearest interactive targets before handling W priority
        let can_interact = !self.player.dead
            && self.fade_alpha < 0.95
            && !self.level_finished
            && self.pending_door_fade.is_none()
            && self.pending_map_transition.is_none();
        self.refresh_nearby_targets(can_interact);

        // W interaction priority: 1. Open note -> 2. Enter door -> 3. Checkpoint (in player) -> 4. Cat NPC
        if can_interact && input.is_just_pressed(Key::Interact) {
            if let Some(idx) = self.nearby_note {
                self.active_note = Some(idx);
                self.player.vel = Vec2::ZERO;
                self.freeze_previous_positions();
                self.player.pending_sfx.push(SfxEvent::NoteOpen);
                return;
            }
            if let Some(door_idx) = self.nearby_door
                && let Some(door) = self.map.doors.get(door_idx)
                && !door.target_map.is_empty()
            {
                self.pending_door_fade =
                    Some((door.target_map.clone(), door.target_door.clone()));
                self.player.vel = Vec2::ZERO;
                self.freeze_previous_positions();
                self.player.pending_sfx.push(SfxEvent::MenuConfirm);
                return;
            }
            if self.nearby_checkpoint.is_none()
                && let Some(cat_idx) = self.nearby_cat
                && let Some(cat) = self.cats.get_mut(cat_idx)
            {
                cat.speak_random(&self.cat_lines, &mut self.rng_state);
            }
        }

        if !self.level_finished && !self.r_hold_reset_done && self.pending_door_fade.is_none() {
            self.level_time += dt;
        }

        // Bottom pit death check
        let map_pixel_size = self.map_pixel_size();
        let map_bottom = map_pixel_size.y;
        if self.player.pos.y > map_bottom && !self.player.dead {
            self.player.dead = true;
            self.player.pending_sfx.push(SfxEvent::Death);
        }

        if self.player.dead && !self.death_counted {
            self.deaths_count += 1;
            self.death_counted = true;
        }

        // Level exit overlap check
        let player_box = self.player.aabb();
        for item in &mut self.map.interactives {
            if item.kind == InteractiveKind::LevelExit {
                let exit_box = AABB::from_pos_size(item.pos, item.size);
                if player_box.overlaps(&exit_box) {
                    if !self.level_finished {
                        self.player.pending_sfx.push(SfxEvent::LevelComplete);
                    }
                    item.activated = true;
                    self.level_finished = true;
                }
            }
        }

        self.update_fade_and_respawn(dt, input);

        // Freeze entity motion during door fade-out transition
        if self.pending_door_fade.is_some() || self.pending_map_transition.is_some() {
            self.freeze_previous_positions();
            return;
        }

        // Physics order (critical): 1. Pushable crates first, 2. Player second
        PushableBox::update_all(
            &mut self.crates,
            dt,
            &self.map.solid_colliders,
            &self.map.one_way_platforms,
            &self.map.ice_colliders,
            &self.map.void_colliders,
            &self.map.spike_colliders,
            map_bottom,
        );

        if self.fade_alpha < 0.95 && !self.level_finished {
            self.player.auto_bhop = self.auto_bhop;
            self.player.update(
                dt,
                input,
                &self.map.solid_colliders,
                &self.map.one_way_platforms,
                &self.map.void_colliders,
                &self.map.spike_colliders,
                &self.map.ice_colliders,
                &mut self.crates,
                &mut self.map.interactives,
            );
            // Save snapshot of current room and all visited rooms when checkpoint activates
            if self.player.checkpoint_just_saved {
                let snap = Self::build_world_snapshot(&self.map, &self.crates);
                self.room_states
                    .insert(self.current_map_path.clone(), snap.clone());
                self.checkpoint_map_path = self.current_map_path.clone();
                self.checkpoint_room_states = self.room_states.clone();
                self.checkpoint_snapshot = snap;
                if let Some((cp_pos, cp_size)) = self.player.checkpoint_saved_tile.take() {
                    self.spawn_or_refresh_saved_popup(cp_pos, cp_size);
                }
                self.player.checkpoint_just_saved = false;
            }
        }

        // Refresh [W] prompt targets after player movement so badges match current frame position
        let can_show_prompts = !self.player.dead
            && self.fade_alpha < 0.95
            && !self.level_finished
            && self.pending_door_fade.is_none()
            && self.pending_map_transition.is_none();
        self.refresh_nearby_targets(can_show_prompts);

        // Smooth camera tracking clamped to map bounds (or centered on small maps)
        self.prev_camera_pos = self.camera_pos;
        let player_center = self.player.pos + self.player.size * 0.5;
        let clamped =
            compute_clamped_camera_target(player_center, self.viewport_size, map_pixel_size);
        let lerp_factor = (dt * 8.5).min(1.0);
        self.camera_pos = self.camera_pos.lerp(clamped, lerp_factor);
    }
}

#[cfg(test)]
mod tests;
