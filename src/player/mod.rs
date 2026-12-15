//! Player entity state, physics constants, and high-level update orchestration.

use glam::Vec2;
use crate::engine::{InputState, Key, SfxEvent, WgpuRenderer};
use crate::map::InteractiveTile;
use crate::physics::{AABB, PushableBox};

pub mod animation;
pub mod collision;
pub mod crate_collision;
pub mod kinematics;
pub mod movement;
pub mod render;
pub mod sprites;
pub mod state;

pub use kinematics::move_towards;
pub use sprites::{AnimTimings, PlayerSpriteSet};
pub use state::PlayerState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerForm {
    Witch,
    Beast,
}

// Multipliers and parameters for The Beast transformation
pub const BEAST_SPEED_MULT: f32 = 1.40;
pub const BEAST_JUMP_MULT: f32 = 1.25;
pub const BEAST_DASH_SPEED_MULT: f32 = 1.35;
pub const BEAST_DASH_DURATION_MULT: f32 = 1.50;
pub const BEAST_HIT_KNOCKBACK_X: f32 = 320.0;
pub const BEAST_HIT_KNOCKBACK_Y: f32 = -380.0;

// Multipliers and physics constants for Ice surfaces
pub const ICE_SPEED_MULT: f32 = 1.35;
pub const ICE_ACCEL: f32 = 450.0;
pub const ICE_FRICTION: f32 = 250.0;

// Animation transition thresholds and timers
pub const RUN_ANIM_SPEED_THRESHOLD: f32 = 180.0;
pub const JUMP_PREP_DURATION: f32 = 0.06;
pub const DASH_FREEZE_DURATION: f32 = 0.15;

// Experimental grounded charge-jump tuning constants
pub const JUMP_CHARGE_MAX_TIME: f32 = 0.35;
pub const JUMP_CHARGE_MIN_RATIO: f32 = 0.55;
pub const JUMP_CHARGE_GROUND_FRICTION: f32 = 900.0;
pub const JUMP_CHARGE_ICE_FRICTION: f32 = 180.0;

pub struct Player {
    pub pos: Vec2,
    pub prev_pos: Vec2,
    pub vel: Vec2,
    pub size: Vec2,
    pub facing: f32,
    pub grounded: bool,
    pub on_ice: bool,
    pub ice_jump_active: bool,
    pub state: PlayerState,
    pub dead: bool,
    pub form: PlayerForm,
    pub invuln_timer: f32,
    pub knockback_lock_timer: f32,
    pub checkpoint_pos: Vec2,
    pub checkpoint_form: PlayerForm,
    pub checkpoint_just_saved: bool,
    pub checkpoint_saved_tile: Option<(Vec2, Vec2)>,
    pub walled_left: bool,
    pub walled_right: bool,
    pub last_wall_dir: Option<i8>,
    pub wall_slide_timer: f32,
    pub wall_jump_lock_timer: f32,
    pub dash_freeze_timer: f32,
    pub dash_timer: f32,
    pub dash_dir: f32,
    pub dash_cooldown: f32,
    pub can_dash: bool,
    pub coyote_timer: f32,
    pub jump_buffer_timer: f32,
    pub wall_jump_buffer_timer: f32,
    pub dash_buffer_timer: f32,
    pub(crate) dash_crate_sfx_played: bool,
    pub jumps_count: u32,
    pub dashes_count: u32,
    pub bhop_velocity: f32,
    pub bhop_timer: f32,
    pub is_bhopping: bool,
    pub auto_bhop: bool,
    pub pending_sfx: Vec<SfxEvent>,
    pub jump_prep_timer: f32,
    pub is_charging_jump: bool,
    pub jump_charge_timer: f32,
    pub is_pushing_crate: bool,
    pub(crate) anim_timer: f32,
    pub(crate) anim_frame: usize,
    pub sprites: Option<PlayerSpriteSet>,
    pub default_timings: AnimTimings,
}

impl Player {
    //------------[Create headless player entity without GPU resources]-------------------
    pub fn new_headless(spawn_pos: Vec2) -> Self {
        Self {
            pos: spawn_pos,
            prev_pos: spawn_pos,
            vel: Vec2::ZERO,
            size: Vec2::new(18.0, 26.0),
            facing: 1.0,
            grounded: false,
            on_ice: false,
            ice_jump_active: false,
            state: PlayerState::Idle,
            dead: false,
            form: PlayerForm::Witch,
            invuln_timer: 0.0,
            knockback_lock_timer: 0.0,
            checkpoint_pos: spawn_pos,
            checkpoint_form: PlayerForm::Witch,
            checkpoint_just_saved: false,
            checkpoint_saved_tile: None,
            walled_left: false,
            walled_right: false,
            last_wall_dir: None,
            wall_slide_timer: 0.0,
            wall_jump_lock_timer: 0.0,
            dash_freeze_timer: 0.0,
            dash_timer: 0.0,
            dash_dir: 1.0,
            dash_cooldown: 0.0,
            can_dash: true,
            coyote_timer: 0.0,
            jump_buffer_timer: 0.0,
            wall_jump_buffer_timer: 0.0,
            dash_buffer_timer: 0.0,
            dash_crate_sfx_played: false,
            jumps_count: 0,
            dashes_count: 0,
            bhop_velocity: 0.0,
            bhop_timer: 0.0,
            is_bhopping: false,
            auto_bhop: true,
            pending_sfx: Vec::new(),
            jump_prep_timer: 0.0,
            is_charging_jump: false,
            jump_charge_timer: 0.0,
            is_pushing_crate: false,
            anim_timer: 0.0,
            anim_frame: 0,
            sprites: None,
            default_timings: AnimTimings::default(),
        }
    }

    //------------[Create player entity with loaded animation strips and anim.cfg timings]-------------------
    pub fn new(spawn_pos: Vec2, renderer: &WgpuRenderer) -> Result<Self, String> {
        let mut player = Self::new_headless(spawn_pos);
        player.sprites = Some(PlayerSpriteSet::load(renderer)?);
        Ok(player)
    }

    //------------[Reset player state and position to checkpoint or spawn]-------------------
    pub fn reset(&mut self, reset_pos: Vec2) {
        self.pos = reset_pos;
        self.prev_pos = reset_pos;
        self.vel = Vec2::ZERO;
        self.grounded = false;
        self.on_ice = false;
        self.ice_jump_active = false;
        self.state = PlayerState::Idle;
        self.dead = false;
        // Restore form saved at the active checkpoint (Witch or Beast)
        self.form = self.checkpoint_form;
        self.checkpoint_just_saved = false;
        self.checkpoint_saved_tile = None;
        self.invuln_timer = 0.0;
        self.knockback_lock_timer = 0.0;
        self.walled_left = false;
        self.walled_right = false;
        self.last_wall_dir = None;
        self.wall_slide_timer = 0.0;
        self.wall_jump_lock_timer = 0.0;
        self.dash_freeze_timer = 0.0;
        self.dash_timer = 0.0;
        self.dash_cooldown = 0.0;
        self.can_dash = true;
        self.coyote_timer = 0.0;
        self.jump_buffer_timer = 0.0;
        self.wall_jump_buffer_timer = 0.0;
        self.dash_buffer_timer = 0.0;
        self.bhop_velocity = 0.0;
        self.bhop_timer = 0.0;
        self.is_bhopping = false;
        self.dash_crate_sfx_played = false;
        self.pending_sfx.clear();
        self.jump_prep_timer = 0.0;
        self.is_charging_jump = false;
        self.jump_charge_timer = 0.0;
        self.is_pushing_crate = false;
        self.anim_timer = 0.0;
        self.anim_frame = 0;
    }

    //------------[Get player collision AABB]-------------------
    pub fn aabb(&self) -> AABB {
        AABB::from_pos_size(self.pos, self.size)
    }

    //------------[Get inset player hazard hurtbox]-------------------
    pub fn hurtbox(&self) -> AABB {
        let inset = Vec2::new(2.0, 2.0);
        AABB::new(self.pos + inset, self.pos + self.size - inset)
    }

    //------------[Check if player is standing on an ice tile]-------------------
    pub fn check_on_ice(&self, ice_tiles: &[AABB]) -> bool {
        if !self.grounded {
            return false;
        }
        let probe_height = 2.0;
        let probe_inset = 2.0;
        let probe_width = self.size.x - probe_inset * 2.0;
        let ice_probe = AABB::from_pos_size(
            Vec2::new(self.pos.x + probe_inset, self.pos.y + self.size.y),
            Vec2::new(probe_width, probe_height),
        );
        ice_tiles.iter().any(|ice| ice_probe.overlaps(ice))
    }

    //------------[Advance player physics, collisions, and animations by one step]-------------------
    // Public signature preserved unchanged for existing headless unit tests
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        dt: f32,
        input: &InputState,
        solid_tiles: &[AABB],
        one_way_platforms: &[AABB],
        void_tiles: &[AABB],
        spike_tiles: &[AABB],
        ice_tiles: &[AABB],
        crates: &mut [PushableBox],
        interactives: &mut [InteractiveTile],
    ) {
        if self.dead {
            return;
        }

        // Reset one-tick checkpoint trigger before processing this frame's interactions
        self.checkpoint_just_saved = false;
        self.checkpoint_saved_tile = None;

        // Store previous position before physics tick for sub-frame interpolation
        self.prev_pos = self.pos;

        let was_grounded = self.grounded;
        let was_on_ice = self.on_ice;
        let prev_state = self.state;

        self.tick_timers_and_buffers(dt, input, ice_tiles);
        self.handle_world_interactions(input, interactives);
        self.try_start_dash(input);

        // Hold player frozen in place during the 150 ms dash impact pause
        if self.step_dash_freeze(dt, prev_state) {
            return;
        }
        self.step_dash_impulse(dt);

        let move_x = self.read_horizontal_input(input);
        self.apply_horizontal_movement(dt, input, move_x, one_way_platforms);
        let is_wall_sliding = self.apply_wall_interaction(dt, input, move_x);
        self.try_jump_or_wall_jump(dt, input, move_x, was_on_ice, one_way_platforms);
        self.apply_gravity(dt, is_wall_sliding);

        // Capture vertical speed before collision zeros it to detect real landings
        let pre_move_vel_y = self.vel.y;
        self.move_and_collide(
            dt,
            input.is_pressed(Key::Down),
            solid_tiles,
            one_way_platforms,
            void_tiles,
            spike_tiles,
            crates,
        );

        if self.dead {
            return;
        }

        self.handle_post_move_events(was_grounded, pre_move_vel_y, solid_tiles, ice_tiles);
        self.update_animation(dt, prev_state, is_wall_sliding);
    }
}

#[cfg(test)]
mod tests;
