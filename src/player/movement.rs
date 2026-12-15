//! Player movement kinematics, timers, dash phases, wall mechanics, and world interactions.

use glam::Vec2;
use crate::engine::{InputState, Key, SfxEvent};
use crate::map::{InteractiveKind, InteractiveTile};
use crate::physics::AABB;
use super::{
    BEAST_DASH_DURATION_MULT, BEAST_DASH_SPEED_MULT, BEAST_JUMP_MULT, BEAST_SPEED_MULT,
    DASH_FREEZE_DURATION, ICE_ACCEL, ICE_FRICTION, ICE_SPEED_MULT, JUMP_CHARGE_GROUND_FRICTION,
    JUMP_CHARGE_ICE_FRICTION, JUMP_CHARGE_MAX_TIME, JUMP_CHARGE_MIN_RATIO, JUMP_PREP_DURATION,
    Player, PlayerForm, PlayerState, move_towards,
};

impl Player {
    //------------[Return horizontal speed multiplier for active player form]-------------------
    fn speed_multiplier(&self) -> f32 {
        match self.form {
            PlayerForm::Beast => BEAST_SPEED_MULT,
            PlayerForm::Witch => 1.0,
        }
    }

    //------------[Return jump height multiplier for active player form]-------------------
    fn jump_multiplier(&self) -> f32 {
        match self.form {
            PlayerForm::Beast => BEAST_JUMP_MULT,
            PlayerForm::Witch => 1.0,
        }
    }

    //------------[Return dash duration and speed multipliers for active player form]-------------------
    fn dash_params(&self) -> (f32, f32, f32) {
        let (dur_mult, spd_mult) = match self.form {
            PlayerForm::Beast => (BEAST_DASH_DURATION_MULT, BEAST_DASH_SPEED_MULT),
            PlayerForm::Witch => (1.0, 1.0),
        };
        (0.20 * dur_mult, 600.0 * spd_mult, 300.0 * spd_mult)
    }

    //------------[Advance cooldowns, coyote time, and input buffers]-------------------
    pub(super) fn tick_timers_and_buffers(
        &mut self,
        dt: f32,
        input: &InputState,
        ice_tiles: &[AABB],
    ) {
        self.is_pushing_crate = false;
        if self.jump_prep_timer > 0.0 {
            self.jump_prep_timer = (self.jump_prep_timer - dt).max(0.0);
        }

        // Detect ice surface under feet before movement logic
        self.on_ice = self.check_on_ice(ice_tiles);

        if self.invuln_timer > 0.0 {
            self.invuln_timer = (self.invuln_timer - dt).max(0.0);
        }
        if self.knockback_lock_timer > 0.0 {
            self.knockback_lock_timer = (self.knockback_lock_timer - dt).max(0.0);
        }
        if self.wall_jump_lock_timer > 0.0 {
            self.wall_jump_lock_timer -= dt;
        }
        if self.dash_cooldown > 0.0 {
            self.dash_cooldown -= dt;
            if self.dash_cooldown <= 0.0 && !self.can_dash {
                self.can_dash = true;
            }
        }
        if self.bhop_timer > 0.0 {
            self.bhop_timer -= dt;
            if self.bhop_timer <= 0.0 && self.grounded {
                self.bhop_velocity = 0.0;
                self.is_bhopping = false;
            }
        }

        if self.grounded {
            self.coyote_timer = 0.12;
            self.can_dash = true;
            // Ground contact resets wall jump limit
            self.last_wall_dir = None;
        } else if self.coyote_timer > 0.0 {
            self.coyote_timer -= dt;
        }

        // Jump and wall-jump buffers (loaded exclusively on fresh press)
        if input.is_just_pressed(Key::Jump) {
            self.jump_buffer_timer = 0.16;
            self.wall_jump_buffer_timer = 0.08;
        } else {
            if self.jump_buffer_timer > 0.0 {
                self.jump_buffer_timer -= dt;
            }
            if self.wall_jump_buffer_timer > 0.0 {
                self.wall_jump_buffer_timer -= dt;
            }
        }

        if input.is_just_pressed(Key::Dash) {
            self.dash_buffer_timer = 0.16;
        } else if self.dash_buffer_timer > 0.0 {
            self.dash_buffer_timer -= dt;
        }
    }

    //------------[Check Moon pickup and W-key checkpoint interactions]-------------------
    pub(super) fn handle_world_interactions(
        &mut self,
        input: &InputState,
        interactives: &mut [InteractiveTile],
    ) {
        // Moon collectible overlap activates The Beast transformation
        let player_box = self.aabb();
        for item in interactives.iter_mut() {
            if item.kind == InteractiveKind::Moon && !item.activated {
                let item_box = AABB::from_pos_size(item.pos, item.size);
                if player_box.overlaps(&item_box) {
                    item.activated = true;
                    self.form = PlayerForm::Beast;
                    self.pending_sfx.push(SfxEvent::BeastTransform);
                }
            }
        }

        if !input.is_just_pressed(Key::Interact) {
            return;
        }

        let player_center = self.pos + self.size * 0.5;

        // Prioritize the closest Checkpoint in interaction range (<= 36 px) so each W press
        // saves position/form/world snapshot, always emits Checkpoint SFX once, and triggers Saved popup
        let mut closest_checkpoint: Option<(usize, f32)> = None;
        for (idx, item) in interactives.iter().enumerate() {
            if item.kind != InteractiveKind::Checkpoint {
                continue;
            }
            let item_center = item.pos + item.size * 0.5;
            let dist = player_center.distance(item_center);
            if dist <= 36.0 && closest_checkpoint.is_none_or(|(_, best)| dist < best) {
                closest_checkpoint = Some((idx, dist));
            }
        }

        if let Some((cp_idx, _)) = closest_checkpoint {
            let item = &mut interactives[cp_idx];
            self.checkpoint_pos = item.pos;
            self.checkpoint_form = self.form;
            item.activated = true;
            self.checkpoint_just_saved = true;
            self.checkpoint_saved_tile = Some((item.pos, item.size));
            self.pending_sfx.push(SfxEvent::Checkpoint);
            return;
        }

        for item in interactives.iter_mut() {
            let item_center = item.pos + item.size * 0.5;
            if player_center.distance(item_center) > 36.0 {
                continue;
            }
            match item.kind {
                InteractiveKind::SpawnPoint => {
                    self.checkpoint_pos = item.pos;
                    self.checkpoint_form = self.form;
                    self.checkpoint_just_saved = true;
                }
                InteractiveKind::LevelExit => {
                    item.activated = true;
                }
                InteractiveKind::Checkpoint | InteractiveKind::Moon => {}
            }
        }
    }

    //------------[Start dash freeze phase when dash buffer and cooldown allow]-------------------
    pub(super) fn try_start_dash(&mut self, input: &InputState) {
        if self.dash_buffer_timer > 0.0
            && self.can_dash
            && self.dash_freeze_timer <= 0.0
            && self.dash_timer <= 0.0
            && self.dash_cooldown <= 0.0
        {
            self.dash_buffer_timer = 0.0;
            let requested_dir = if input.is_pressed(Key::Right) {
                1.0
            } else if input.is_pressed(Key::Left) {
                -1.0
            } else {
                self.facing
            };

            self.dash_dir = requested_dir.signum();
            self.facing = self.dash_dir;
            // Cancel any grounded jump charge so Shift always escapes crouch cleanly
            self.is_charging_jump = false;
            self.jump_charge_timer = 0.0;
            // Hold player mid-air for 150 ms so the 2-frame dash1 -> dash2 freeze animation reads clearly
            self.dash_freeze_timer = DASH_FREEZE_DURATION;
            self.jump_prep_timer = 0.0;
            self.vel = Vec2::ZERO;
            self.can_dash = false;
            self.dash_cooldown = 0.45;
            self.dashes_count += 1;
            // Allow CrateDash SFX once for this new dash
            self.dash_crate_sfx_played = false;
            self.pending_sfx.push(SfxEvent::Dash);
        }
    }

    //------------[Advance dash freeze timer, play freeze frames, and launch dash when freeze ends]-------------------
    pub(super) fn step_dash_freeze(&mut self, dt: f32, prev_state: PlayerState) -> bool {
        if self.dash_freeze_timer <= 0.0 {
            return false;
        }
        self.dash_freeze_timer -= dt;
        self.vel = Vec2::ZERO;
        self.state = PlayerState::DashFreeze;
        if self.state != prev_state {
            self.anim_timer = 0.0;
            self.anim_frame = 0;
        }

        if self.dash_freeze_timer <= 0.0 {
            let (dash_dur, dash_spd, _) = self.dash_params();
            self.dash_timer = dash_dur;
            self.vel.x = self.dash_dir * dash_spd;
            self.vel.y = 0.0;
            self.state = PlayerState::Dash;
            false
        } else {
            // Advance non-looping DashFreeze frames (dash1 -> dash2) while frozen in mid-air
            self.advance_animation_frames(dt);
            true
        }
    }

    //------------[Advance active dash impulse with linear speed taper]-------------------
    pub(super) fn step_dash_impulse(&mut self, dt: f32) {
        if self.dash_timer <= 0.0 {
            return;
        }
        self.dash_timer -= dt;
        self.vel.y = 0.0;
        self.jump_prep_timer = 0.0;
        self.state = PlayerState::Dash;

        let (dash_dur, max_dash_spd, exit_dash_spd) = self.dash_params();
        let t = (self.dash_timer / dash_dur).clamp(0.0, 1.0);
        let current_dash_speed = exit_dash_spd + (max_dash_spd - exit_dash_spd) * t;
        self.vel.x = self.dash_dir * current_dash_speed;

        if self.dash_timer <= 0.0 {
            self.vel.x = self.dash_dir * exit_dash_spd;
            self.bhop_velocity = self.dash_dir * exit_dash_spd;
            self.bhop_timer = 0.25;
            self.is_bhopping = true;
        }
    }

    //------------[Read horizontal input axis and cancel wall-jump lock on counter-steer]-------------------
    pub(super) fn read_horizontal_input(&mut self, input: &InputState) -> f32 {
        let mut move_x = 0.0_f32;
        if input.is_pressed(Key::Right) {
            move_x += 1.0;
        }
        if input.is_pressed(Key::Left) {
            move_x -= 1.0;
        }
        if move_x != 0.0
            && (move_x.signum() != self.vel.x.signum() || self.wall_jump_lock_timer <= 0.04)
        {
            self.wall_jump_lock_timer = 0.0;
        }
        move_x
    }

    //------------[Check whether player is entering, holding, or releasing grounded jump charge]-------------------
    fn should_use_charge_slide(&self, input: &InputState, one_way_platforms: &[AABB]) -> bool {
        if !self.grounded || self.dash_timer > 0.0 {
            return false;
        }
        // S + Space on a one-way platform drops through instead of crouch-charging
        if input.is_pressed(Key::Down) && self.is_standing_on_one_way(one_way_platforms) {
            return false;
        }
        if self.is_charging_jump {
            return true;
        }
        let start_charge =
            self.jump_buffer_timer > 0.0 || (self.auto_bhop && input.is_pressed(Key::Jump));
        start_charge && input.is_pressed(Key::Jump)
    }

    //------------[Apply ground, ice, crouch-charge slide, and air horizontal movement]-------------------
    pub(super) fn apply_horizontal_movement(
        &mut self,
        dt: f32,
        input: &InputState,
        move_x: f32,
        one_way_platforms: &[AABB],
    ) {
        if self.dash_timer > 0.0
            || self.wall_jump_lock_timer > 0.0
            || self.knockback_lock_timer > 0.0
        {
            return;
        }

        // Slide smoothly to a stop while crouch-charging a grounded jump, allowing aim without accelerating
        if self.should_use_charge_slide(input, one_way_platforms) {
            if move_x != 0.0 {
                self.facing = move_x.signum();
            }
            if input.is_pressed(Key::Jump) {
                let charge_friction = if self.on_ice {
                    JUMP_CHARGE_ICE_FRICTION
                } else {
                    JUMP_CHARGE_GROUND_FRICTION
                };
                self.vel.x = move_towards(self.vel.x, 0.0, charge_friction * dt);
            }
            return;
        }

        let speed_mult = self.speed_multiplier();
        let max_ground_speed =
            250.0 * speed_mult * if self.on_ice { ICE_SPEED_MULT } else { 1.0 };

        if self.grounded {
            let accel = if self.on_ice { ICE_ACCEL } else { 1800.0 };
            let friction = if self.on_ice { ICE_FRICTION } else { 2000.0 };

            if self.bhop_timer > 0.0 && self.is_bhopping {
                // Skip ground friction during active bhop window
                self.bhop_timer -= dt;
                if move_x != 0.0 {
                    self.facing = move_x;
                }
            } else {
                self.is_bhopping = false;
                if move_x != 0.0 {
                    self.facing = move_x;
                    self.vel.x = move_towards(self.vel.x, move_x * max_ground_speed, accel * dt);
                } else {
                    self.vel.x = move_towards(self.vel.x, 0.0, friction * dt);
                }
            }
            return;
        }

        // Cancel ice jump bonus on air counter-steer
        if self.ice_jump_active
            && move_x != 0.0
            && move_x.signum() != self.vel.x.signum()
            && self.vel.x.abs() > 20.0
        {
            self.ice_jump_active = false;
        }

        let ice_mult = if self.ice_jump_active {
            ICE_SPEED_MULT
        } else {
            1.0
        };
        let effective_air_cap = 300.0 * speed_mult * ice_mult;

        if move_x != 0.0 {
            self.facing = move_x;
            if self.is_bhopping && move_x.signum() == self.vel.x.signum() {
                self.vel.x = move_towards(self.vel.x, move_x * effective_air_cap, 420.0 * dt);
            } else {
                let target_speed = if self.is_bhopping {
                    self.vel.x.abs().min(effective_air_cap)
                } else if self.ice_jump_active {
                    (250.0 * speed_mult * ICE_SPEED_MULT).min(effective_air_cap)
                } else {
                    250.0 * speed_mult
                };
                let air_accel =
                    if move_x.signum() != self.vel.x.signum() && self.vel.x.abs() > 20.0 {
                        3200.0
                    } else {
                        1500.0
                    };
                self.vel.x = move_towards(self.vel.x, move_x * target_speed, air_accel * dt);
                if move_x.signum() != self.vel.x.signum() {
                    self.is_bhopping = false;
                }
            }
        } else if !self.is_bhopping {
            let air_base_speed = 250.0 * speed_mult * ice_mult;
            if self.vel.x.abs() > air_base_speed {
                self.vel.x = move_towards(
                    self.vel.x,
                    self.vel.x.signum() * air_base_speed,
                    950.0 * dt,
                );
            }
        }

        self.vel.x = self.vel.x.clamp(-effective_air_cap, effective_air_cap);
    }

    //------------[Apply wall slide for Witch or wall stick/slide for Beast]-------------------
    pub(super) fn apply_wall_interaction(
        &mut self,
        dt: f32,
        input: &InputState,
        move_x: f32,
    ) -> bool {
        let touching_wall_dir = (!self.grounded)
            && ((self.walled_left && move_x < 0.0) || (self.walled_right && move_x > 0.0));

        if !touching_wall_dir || self.dash_timer > 0.0 || self.vel.y < -180.0 {
            self.wall_slide_timer = 0.0;
            return false;
        }

        match (self.form, input.is_pressed(Key::Down)) {
            (PlayerForm::Beast, false) => {
                // Beast clings stationary to the wall until Down is pressed
                self.wall_slide_timer = 0.0;
                self.vel.y = 0.0;
            }
            _ => {
                // Witch always slides; Beast slides while holding Down
                self.wall_slide_timer += dt;
                self.vel.y = (35.0 + self.wall_slide_timer * 480.0).min(440.0);
            }
        }

        self.jump_prep_timer = 0.0;
        true
    }

    //------------[Check whether player feet are resting directly on a one-way platform]-------------------
    fn is_standing_on_one_way(&self, one_way_platforms: &[AABB]) -> bool {
        if !self.grounded || one_way_platforms.is_empty() {
            return false;
        }
        let foot_probe = AABB::from_pos_size(
            Vec2::new(self.pos.x, self.pos.y + self.size.y),
            Vec2::new(self.size.x, 1.0),
        );
        let bottom = self.pos.y + self.size.y;
        one_way_platforms
            .iter()
            .any(|plat| bottom <= plat.min.y + 4.0 && foot_probe.overlaps(plat))
    }

    //------------[Launch player upward from a grounded charge jump while preserving slide momentum]-------------------
    fn launch_charged_jump(&mut self, move_x: f32, charge_ratio: f32) {
        let clamped_ratio = charge_ratio.clamp(0.0, 1.0);
        let strength = JUMP_CHARGE_MIN_RATIO + (1.0 - JUMP_CHARGE_MIN_RATIO) * clamped_ratio;

        if self.on_ice {
            self.ice_jump_active = true;
        }

        // Keep faster same-direction slide momentum when holding A/D, or grant run-speed launch boost;
        // when releasing without directional input, preserve remaining crouch-slide velocity as-is
        if move_x != 0.0 {
            let dir = move_x.signum();
            let ice_mult = if self.ice_jump_active {
                ICE_SPEED_MULT
            } else {
                1.0
            };
            let target_launch_speed = 250.0 * self.speed_multiplier() * ice_mult;
            let same_slide_dir = self.vel.x != 0.0 && self.vel.x.signum() == dir;
            self.vel.x = if same_slide_dir {
                dir * self.vel.x.abs().max(target_launch_speed)
            } else {
                dir * target_launch_speed
            };
            self.facing = dir;
            if !same_slide_dir {
                self.is_bhopping = false;
                self.bhop_velocity = 0.0;
            }
        }

        // Keep airborne bhop state active when launching within the post-dash bhop window
        let preserve_bhop = self.bhop_timer > 0.0 && self.is_bhopping && self.vel.x.abs() > 200.0;
        if preserve_bhop {
            self.bhop_velocity = self.vel.x;
            self.is_bhopping = true;
        } else {
            self.is_bhopping = false;
            self.bhop_velocity = 0.0;
        }

        self.vel.y = -520.0 * self.jump_multiplier() * strength;
        self.grounded = false;
        self.is_charging_jump = false;
        self.jump_charge_timer = 0.0;
        self.coyote_timer = 0.0;
        self.jump_prep_timer = 0.0;
        self.jump_buffer_timer = 0.0;
        self.wall_jump_buffer_timer = 0.0;
        self.bhop_timer = 0.0;
        self.jumps_count += 1;
        self.pending_sfx.push(SfxEvent::Jump);
    }

    //------------[Execute wall jump, coyote air jump, or grounded charge jump]-------------------
    pub(super) fn try_jump_or_wall_jump(
        &mut self,
        dt: f32,
        input: &InputState,
        move_x: f32,
        was_on_ice: bool,
        one_way_platforms: &[AABB],
    ) {
        if self.dash_timer > 0.0 {
            self.is_charging_jump = false;
            self.jump_charge_timer = 0.0;
            return;
        }

        let can_jump_left = self.walled_left && self.last_wall_dir != Some(-1);
        let can_jump_right = self.walled_right && self.last_wall_dir != Some(1);
        let wall_jump_dir = match (can_jump_left, can_jump_right) {
            (true, true) => Some(if self.last_wall_dir == Some(-1) { 1 } else { -1 }),
            (true, false) => Some(-1),
            (false, true) => Some(1),
            (false, false) => None,
        };

        // 1. Mid-air wall jump stays immediate on Space press
        if self.wall_jump_buffer_timer > 0.0
            && !self.grounded
            && let Some(wall_dir) = wall_jump_dir
        {
            let push_dir = if wall_dir == -1 { 1.0 } else { -1.0 };
            self.vel.x = push_dir * 250.0 * self.speed_multiplier();
            self.vel.y = -500.0 * self.jump_multiplier();
            self.facing = push_dir;
            self.wall_jump_lock_timer = 0.08;
            self.wall_slide_timer = 0.0;
            self.is_charging_jump = false;
            self.jump_charge_timer = 0.0;
            // Wall jumps skip JumpPrep and enter Jump immediately
            self.jump_prep_timer = 0.0;
            self.jump_buffer_timer = 0.0;
            self.wall_jump_buffer_timer = 0.0;
            self.coyote_timer = 0.0;
            self.jumps_count += 1;
            self.is_bhopping = false;
            self.last_wall_dir = Some(wall_dir);
            self.ice_jump_active = false;
            self.pending_sfx.push(SfxEvent::WallJump);
            return;
        }

        // 2. Abort jump charge without launching if ground vanished beneath player
        if self.is_charging_jump && !self.grounded {
            self.is_charging_jump = false;
            self.jump_charge_timer = 0.0;
            return;
        }

        // 3. Allow S + Space on a one-way platform to drop through cleanly instead of charging
        if self.grounded
            && input.is_pressed(Key::Down)
            && self.is_standing_on_one_way(one_way_platforms)
        {
            self.is_charging_jump = false;
            self.jump_charge_timer = 0.0;
            self.jump_buffer_timer = 0.0;
            self.wall_jump_buffer_timer = 0.0;
            return;
        }

        // 4. Advance active grounded jump charge while Space is held, or launch on release
        if self.is_charging_jump && self.grounded {
            if move_x != 0.0 {
                self.facing = move_x.signum();
            }
            if input.is_pressed(Key::Jump) {
                self.jump_charge_timer = (self.jump_charge_timer + dt).min(JUMP_CHARGE_MAX_TIME);
                self.jump_buffer_timer = 0.0;
                self.wall_jump_buffer_timer = 0.0;
            } else {
                let charge_ratio = self.jump_charge_timer / JUMP_CHARGE_MAX_TIME;
                self.launch_charged_jump(move_x, charge_ratio);
            }
            return;
        }

        // 5. Enter grounded jump charge when Space is pressed or held on ground
        if self.grounded {
            let start_charge =
                self.jump_buffer_timer > 0.0 || (self.auto_bhop && input.is_pressed(Key::Jump));
            if start_charge {
                if input.is_pressed(Key::Jump) {
                    self.is_charging_jump = true;
                    self.jump_charge_timer = 0.0;
                    if move_x != 0.0 {
                        self.facing = move_x.signum();
                    }
                    self.jump_buffer_timer = 0.0;
                    self.wall_jump_buffer_timer = 0.0;
                } else {
                    // Buffered tap released before landing executes an instant minimum-charge hop
                    self.launch_charged_jump(move_x, 0.0);
                }
            }
            return;
        }

        // 6. Airborne coyote-time jump stays immediate at full jump force
        if !(self.jump_buffer_timer > 0.0 && self.coyote_timer > 0.0) {
            return;
        }

        if was_on_ice {
            self.ice_jump_active = true;
        }

        let speed_mult = self.speed_multiplier();
        let max_air_speed = 300.0
            * speed_mult
            * if self.ice_jump_active {
                ICE_SPEED_MULT
            } else {
                1.0
            };

        let is_bhop_timing = self.bhop_timer > 0.0 && self.is_bhopping;
        if is_bhop_timing {
            let current_spd = self
                .vel
                .x
                .abs()
                .max(self.bhop_velocity.abs())
                .max(250.0 * speed_mult);
            let boosted_spd = (current_spd + 25.0).min(max_air_speed);
            let dir = if move_x != 0.0 {
                move_x.signum()
            } else if self.vel.x != 0.0 {
                self.vel.x.signum()
            } else {
                self.facing
            };
            self.vel.x = dir * boosted_spd;
            self.facing = dir;
            self.bhop_velocity = self.vel.x;
            self.is_bhopping = true;
        } else {
            self.is_bhopping = false;
        }

        self.vel.y = -520.0 * self.jump_multiplier();
        self.grounded = false;
        self.coyote_timer = 0.0;
        self.jump_prep_timer = JUMP_PREP_DURATION;
        self.jump_buffer_timer = 0.0;
        self.wall_jump_buffer_timer = 0.0;
        self.bhop_timer = 0.0;
        self.jumps_count += 1;
        self.pending_sfx.push(SfxEvent::Jump);
    }

    //------------[Apply jump ascent and fall gravity curve without release-cut]-------------------
    pub(super) fn apply_gravity(&mut self, dt: f32, is_wall_sliding: bool) {
        if self.dash_timer > 0.0 || is_wall_sliding {
            return;
        }
        // Jump height is determined by ground charge duration, so ascending gravity stays constant
        let gravity = if self.vel.y < 0.0 {
            1200.0
        } else if self.vel.y < 200.0 {
            1350.0
        } else {
            1750.0
        };
        self.vel.y = (self.vel.y + gravity * dt).min(720.0);
    }

    //------------[Handle landing events, bonus resets, and wall probe refresh]-------------------
    pub(super) fn handle_post_move_events(
        &mut self,
        was_grounded: bool,
        pre_move_vel_y: f32,
        solid_tiles: &[AABB],
        ice_tiles: &[AABB],
    ) {
        if !self.grounded && self.is_charging_jump {
            // Abort jump charge immediately if ground disappears underneath after collision
            self.is_charging_jump = false;
            self.jump_charge_timer = 0.0;
        }

        if !was_grounded && self.grounded {
            self.jump_prep_timer = 0.0;
            if pre_move_vel_y > 30.0 {
                self.pending_sfx.push(SfxEvent::Land);
            }
            if self.is_bhopping && self.bhop_velocity.abs() > 200.0 {
                self.bhop_timer = 0.15;
            } else {
                self.bhop_timer = 0.0;
                self.is_bhopping = false;
                self.bhop_velocity = 0.0;
            }
        }

        if self.grounded || self.vel.x == 0.0 {
            self.ice_jump_active = false;
        }
        if self.grounded {
            self.last_wall_dir = None;
        }

        self.on_ice = self.check_on_ice(ice_tiles);
        self.update_wall_probes(solid_tiles);
    }
}
