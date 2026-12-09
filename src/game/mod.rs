//! Gameplay coordinator managing map state, player entity, 512x288 camera tracking, and HUD.

mod interact;
mod render;

use glam::Vec2;
use crate::engine::{InputState, Key, SfxEvent, Texture, WORLD_VIEWPORT_SIZE, WgpuRenderer};
use crate::map::{InteractiveKind, TmxMap};
use crate::physics::{AABB, PushableBox};
use crate::player::{Player, PlayerForm};

// Saved physics state for one pushable crate captured at a checkpoint
#[derive(Debug, Clone)]
pub struct CrateSnapshot {
    pub pos: Vec2,
    pub vel: Vec2,
    pub grounded: bool,
    pub on_ice: bool,
    pub active: bool,
}

// Saved world state (interactive flags and crate states) restored on checkpoint respawn
#[derive(Debug, Clone)]
pub struct CheckpointWorldSnapshot {
    pub interactive_activated: Vec<bool>,
    pub crates: Vec<CrateSnapshot>,
}

pub struct Game {
    pub map: TmxMap,
    pub player: Player,
    pub crates: Vec<PushableBox>,
    pub checkpoint_snapshot: CheckpointWorldSnapshot,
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
    pub nearby_checkpoint: Option<usize>,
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

impl Game {
    //------------[Create game instance and load initial map]-------------------
    pub fn new(map_path: &str, renderer: &WgpuRenderer) -> Result<Self, String> {
        let map = TmxMap::load_from_file(map_path, renderer)?;
        let player = Player::new(map.initial_spawn_pos, renderer)?;
        let bg_texture = Texture::from_file(
            &renderer.device,
            &renderer.queue,
            "assets/backgrounds/bg.png",
            &renderer.texture_bind_group_layout,
        )?;
        let note_paper_texture = Self::load_optional_note_texture(renderer);

        let crates: Vec<PushableBox> = map
            .crate_spawns
            .iter()
            .map(|&pos| PushableBox::new(pos))
            .collect();
        let checkpoint_snapshot = Self::build_world_snapshot(&map, &crates);
        let mut game = Self {
            map,
            player,
            crates,
            checkpoint_snapshot,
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
            timestep_mode_name: "Dynamic (Smooth)".to_string(),
            auto_bhop: true,
            r_hold_reset_done: false,
            death_counted: false,
            active_note: None,
            nearby_note: None,
            nearby_checkpoint: None,
            note_paper_texture,
        };
        game.snap_camera_to_player();
        Ok(game)
    }

    //------------[Create headless game instance for unit tests without GPU resources]-------------------
    #[cfg(test)]
    pub(crate) fn new_headless(map: TmxMap) -> Self {
        let player = Player::new_headless(map.initial_spawn_pos);
        let crates: Vec<PushableBox> = map
            .crate_spawns
            .iter()
            .map(|&pos| PushableBox::new(pos))
            .collect();
        let checkpoint_snapshot = Self::build_world_snapshot(&map, &crates);
        let mut game = Self {
            map,
            player,
            crates,
            checkpoint_snapshot,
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
            nearby_checkpoint: None,
            note_paper_texture: None,
        };
        game.snap_camera_to_player();
        game
    }

    //------------[Build world snapshot from current interactive flags and pushable crates]-------------------
    fn build_world_snapshot(map: &TmxMap, crates: &[PushableBox]) -> CheckpointWorldSnapshot {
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
        CheckpointWorldSnapshot {
            interactive_activated,
            crates,
        }
    }

    //------------[Restore map interactive flags and pushable crates from checkpoint snapshot]-------------------
    fn restore_world_snapshot(&mut self) {
        for (item, &was_activated) in self
            .map
            .interactives
            .iter_mut()
            .zip(self.checkpoint_snapshot.interactive_activated.iter())
        {
            item.activated = was_activated;
        }

        for (krate, snap) in self
            .crates
            .iter_mut()
            .zip(self.checkpoint_snapshot.crates.iter())
        {
            krate.pos = snap.pos;
            krate.prev_pos = snap.pos;
            krate.vel = snap.vel;
            krate.grounded = snap.grounded;
            krate.on_ice = snap.on_ice;
            krate.active = snap.active;
        }
    }

    //------------[Compute current map dimensions in world pixels]-------------------
    fn map_pixel_size(&self) -> Vec2 {
        Vec2::new(self.map.width as f32, self.map.height as f32) * self.map.tile_size
    }

    //------------[Sync previous positions to current ones while frozen on a note]-------------------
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

    //------------[Reset full level progress back to initial spawn]-------------------
    pub fn full_restart(&mut self) {
        // Full restart clears checkpoint state back to Witch form at initial spawn
        self.player.checkpoint_form = PlayerForm::Witch;
        self.player.checkpoint_pos = self.map.initial_spawn_pos;
        self.player.reset(self.map.initial_spawn_pos);
        for krate in &mut self.crates {
            krate.reset();
        }
        // Reset all collectible, checkpoint, and exit flags for a fresh run
        for item in &mut self.map.interactives {
            if matches!(
                item.kind,
                InteractiveKind::Moon | InteractiveKind::Checkpoint | InteractiveKind::LevelExit
            ) {
                item.activated = false;
            }
        }
        // Save fresh initial map state as the baseline checkpoint snapshot
        self.checkpoint_snapshot = Self::build_world_snapshot(&self.map, &self.crates);
        self.snap_camera_to_player();
        self.fade_alpha = 0.0;
        self.level_time = 0.0;
        self.deaths_count = 0;
        self.player.jumps_count = 0;
        self.player.dashes_count = 0;
        self.level_finished = false;
        self.r_hold_reset_done = false;
        self.death_counted = false;
        self.active_note = None;
        self.nearby_note = None;
        self.nearby_checkpoint = None;
    }

    //------------[Load new TMX map and reset gameplay state]-------------------
    pub fn change_map(&mut self, map_path: &str, renderer: &WgpuRenderer) -> Result<(), String> {
        self.map = TmxMap::load_from_file(map_path, renderer)?;
        self.note_paper_texture = Self::load_optional_note_texture(renderer);
        self.crates = self
            .map
            .crate_spawns
            .iter()
            .map(|&pos| PushableBox::new(pos))
            .collect();
        self.full_restart();
        Ok(())
    }

    //------------[Respawn player and restore saved world state at active checkpoint]-------------------
    pub fn reset_level(&mut self) {
        let respawn_pos = self.player.checkpoint_pos;
        self.player.reset(respawn_pos);
        self.restore_world_snapshot();
        self.snap_camera_to_player();
        self.death_counted = false;
        self.active_note = None;
        self.nearby_note = None;
        self.nearby_checkpoint = None;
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

    //------------[Update blackout fade for hold-R full restart and death checkpoint respawn]-------------------
    fn update_fade_and_respawn(&mut self, dt: f32, input: &InputState) {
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
            } else if self.fade_alpha > 0.0 {
                self.fade_alpha = (self.fade_alpha - dt * 3.0).max(0.0);
            }
        }
    }

    //------------[Advance gameplay simulation by one step]-------------------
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

        // Track nearest readable note and checkpoint before movement or interaction
        let can_interact = !self.player.dead && self.fade_alpha < 0.95 && !self.level_finished;
        self.nearby_note = if can_interact {
            self.find_nearby_note()
        } else {
            None
        };
        self.nearby_checkpoint = if can_interact {
            self.find_nearby_checkpoint()
        } else {
            None
        };

        if can_interact
            && input.is_just_pressed(Key::Interact)
            && let Some(idx) = self.nearby_note
        {
            self.active_note = Some(idx);
            self.player.vel = Vec2::ZERO;
            self.freeze_previous_positions();
            self.player.pending_sfx.push(SfxEvent::NoteOpen);
            return;
        }

        if !self.level_finished && !self.r_hold_reset_done {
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
            // Save world snapshot whenever the player activates or updates a checkpoint
            if self.player.checkpoint_just_saved {
                self.checkpoint_snapshot = Self::build_world_snapshot(&self.map, &self.crates);
                self.player.checkpoint_just_saved = false;
            }
        }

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
