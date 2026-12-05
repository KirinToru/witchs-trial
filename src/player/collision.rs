//! Sub-stepped player collision resolution against world tiles, hazards, and one-way platforms.

use glam::Vec2;
use crate::engine::SfxEvent;
use crate::physics::{AABB, PushableBox};
use super::{BEAST_HIT_KNOCKBACK_X, BEAST_HIT_KNOCKBACK_Y, Player, PlayerForm};

impl Player {
    //------------[Check overlap between player hurtbox and hazard list]-------------------
    pub fn check_hazard_collision(&self, hazard_tiles: &[AABB]) -> bool {
        let box_hurt = self.hurtbox();
        hazard_tiles.iter().any(|h| box_hurt.overlaps(h))
    }

    //------------[Handle spike hazard collision and Beast revert or Witch death]-------------------
    pub fn handle_spike_collision(&mut self, spike_tiles: &[AABB]) {
        if !self.check_hazard_collision(spike_tiles) || self.invuln_timer > 0.0 {
            return;
        }

        match self.form {
            PlayerForm::Beast => {
                // Revert to Witch form with 2.0 s invulnerability and knockback
                self.form = PlayerForm::Witch;
                self.invuln_timer = 2.0;
                self.knockback_lock_timer = 0.15;
                self.dash_timer = 0.0;
                self.dash_freeze_timer = 0.0;
                self.pending_sfx.push(SfxEvent::BeastHurt);

                let knockback_dir = if self.vel.x.abs() > 10.0 {
                    -self.vel.x.signum()
                } else {
                    -self.facing.signum()
                };
                self.vel.x = knockback_dir * BEAST_HIT_KNOCKBACK_X;
                self.vel.y = BEAST_HIT_KNOCKBACK_Y;
                self.grounded = false;
            }
            PlayerForm::Witch => {
                if !self.dead {
                    self.pending_sfx.push(SfxEvent::Death);
                }
                self.dead = true;
            }
        }
    }

    //------------[Execute sub-stepped movement and collision resolution]-------------------
    // Public signature preserved unchanged for existing headless unit tests
    #[allow(clippy::too_many_arguments)]
    pub fn move_and_collide(
        &mut self,
        dt: f32,
        dropping_down: bool,
        solid_tiles: &[AABB],
        one_way_platforms: &[AABB],
        void_tiles: &[AABB],
        spike_tiles: &[AABB],
        crates: &mut [PushableBox],
    ) {
        // Split fast moves into <= 8.0 px sub-steps to prevent wall tunneling
        let max_displacement = (self.vel.x.abs() * dt).max(self.vel.y.abs() * dt);
        let steps = ((max_displacement / 8.0).ceil() as usize).max(1);
        let sub_dt = dt / steps as f32;

        for _ in 0..steps {
            let step_prev_pos = self.pos;

            if self.check_hazard_collision(void_tiles) {
                if !self.dead {
                    self.pending_sfx.push(SfxEvent::Death);
                }
                self.dead = true;
                break;
            }

            self.handle_spike_collision(spike_tiles);
            if self.dead {
                break;
            }

            self.resolve_horizontal_movement(sub_dt, solid_tiles);
            self.resolve_horizontal_crates(sub_dt, crates, solid_tiles, void_tiles, spike_tiles);
            self.resolve_vertical_movement(sub_dt, solid_tiles, crates);
            self.resolve_one_way_platforms(step_prev_pos, dropping_down, one_way_platforms);

            if self.check_hazard_collision(void_tiles) {
                if !self.dead {
                    self.pending_sfx.push(SfxEvent::Death);
                }
                self.dead = true;
                break;
            }

            self.handle_spike_collision(spike_tiles);
            if self.dead {
                break;
            }
        }
    }

    //------------[Resolve horizontal movement against solid walls]-------------------
    pub fn resolve_horizontal_movement(&mut self, dt: f32, solid_tiles: &[AABB]) {
        if self.vel.x == 0.0 {
            return;
        }
        self.pos.x += self.vel.x * dt;
        let mut player_box = self.aabb();
        for wall in solid_tiles {
            if player_box.overlaps(wall) {
                if self.vel.x > 0.0 {
                    self.pos.x = wall.min.x - self.size.x;
                } else if self.vel.x < 0.0 {
                    self.pos.x = wall.max.x;
                }
                self.vel.x = 0.0;
                player_box = self.aabb();
            }
        }
    }

    //------------[Resolve vertical movement against solid tiles and crates]-------------------
    pub fn resolve_vertical_movement(
        &mut self,
        dt: f32,
        solid_tiles: &[AABB],
        crates: &[PushableBox],
    ) {
        let was_grounded = self.grounded;
        let prev_y = self.pos.y;
        let prev_bottom = self.pos.y + self.size.y;
        self.pos.y += self.vel.y * dt;
        self.grounded = false;
        let mut player_box = self.aabb();

        // 1. Solid tiles
        for wall in solid_tiles {
            if player_box.overlaps(wall) {
                if self.vel.y > 0.0 {
                    self.pos.y = wall.min.y - self.size.y;
                    self.vel.y = 0.0;
                    self.grounded = true;
                } else if self.vel.y < 0.0 {
                    self.pos.y = wall.max.y;
                    self.vel.y = 0.0;
                }
                player_box = self.aabb();
            }
        }

        // 2. Active crates (only land from above or bump head from below)
        for krate in crates {
            if !krate.active {
                continue;
            }
            let crate_box = krate.aabb();
            if player_box.overlaps(&crate_box) {
                if self.vel.y > 0.0 && prev_bottom <= crate_box.min.y + 4.0 {
                    self.pos.y = crate_box.min.y - self.size.y;
                    self.vel.y = 0.0;
                    self.grounded = true;
                } else if self.vel.y < 0.0 && prev_y >= crate_box.max.y - 1.0 {
                    self.pos.y = crate_box.max.y;
                    self.vel.y = 0.0;
                }
                player_box = self.aabb();
            }
        }

        // Re-clamp against solid tiles so crate resolution never pushes player into floor or ceiling
        for wall in solid_tiles {
            if player_box.overlaps(wall) {
                let player_center_y = self.pos.y + self.size.y * 0.5;
                let wall_center_y = (wall.min.y + wall.max.y) * 0.5;
                if player_center_y < wall_center_y {
                    self.pos.y = wall.min.y - self.size.y;
                    if self.vel.y > 0.0 {
                        self.vel.y = 0.0;
                    }
                    self.grounded = true;
                } else {
                    self.pos.y = wall.max.y;
                    if self.vel.y < 0.0 {
                        self.vel.y = 0.0;
                    }
                }
                player_box = self.aabb();
            }
        }

        // 3. Keep player grounded on floor or crate when tiny gravity step is below f32 precision
        if !self.grounded && was_grounded && self.vel.y >= 0.0 {
            let ground_probe = AABB::from_pos_size(
                Vec2::new(self.pos.x, self.pos.y + self.size.y),
                Vec2::new(self.size.x, 0.5),
            );
            for wall in solid_tiles {
                if ground_probe.overlaps(wall) {
                    self.pos.y = wall.min.y - self.size.y;
                    self.vel.y = 0.0;
                    self.grounded = true;
                    return;
                }
            }
            for krate in crates {
                if !krate.active {
                    continue;
                }
                let crate_box = krate.aabb();
                if ground_probe.overlaps(&crate_box) {
                    self.pos.y = crate_box.min.y - self.size.y;
                    self.vel.y = 0.0;
                    self.grounded = true;
                    return;
                }
            }
        }
    }

    //------------[Resolve landing on one-way platforms]-------------------
    pub fn resolve_one_way_platforms(
        &mut self,
        prev_pos: Vec2,
        dropping_down: bool,
        one_way_platforms: &[AABB],
    ) {
        if dropping_down || self.vel.y < 0.0 {
            return;
        }
        let prev_bottom = prev_pos.y + self.size.y;
        let current_bottom = self.pos.y + self.size.y;
        // Extend foot probe 0.5 px downward so standing stays stable at very high FPS
        let probe_box = AABB::from_pos_size(self.pos, self.size + Vec2::new(0.0, 0.5));

        for plat in one_way_platforms {
            if prev_bottom <= plat.min.y + 4.0 && current_bottom >= plat.min.y - 1e-4 {
                let plat_horizontal = AABB::from_pos_size(
                    Vec2::new(plat.min.x, plat.min.y),
                    Vec2::new(plat.max.x - plat.min.x, 8.0),
                );
                if probe_box.overlaps(&plat_horizontal) {
                    self.pos.y = plat.min.y - self.size.y;
                    self.vel.y = 0.0;
                    self.grounded = true;
                    break;
                }
            }
        }
    }

    //------------[Refresh left and right wall proximity probes]-------------------
    pub fn update_wall_probes(&mut self, solid_tiles: &[AABB]) {
        let probe_margin = 2.0;
        let left_probe = AABB::from_pos_size(
            self.pos + Vec2::new(-probe_margin, 4.0),
            Vec2::new(probe_margin, self.size.y - 8.0),
        );
        let right_probe = AABB::from_pos_size(
            self.pos + Vec2::new(self.size.x, 4.0),
            Vec2::new(probe_margin, self.size.y - 8.0),
        );

        let mut left = false;
        let mut right = false;
        for wall in solid_tiles {
            if !left && left_probe.overlaps(wall) {
                left = true;
            }
            if !right && right_probe.overlaps(wall) {
                right = true;
            }
            if left && right {
                break;
            }
        }
        self.walled_left = left;
        self.walled_right = right;
    }
}
