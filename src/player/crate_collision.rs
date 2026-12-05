//! Horizontal player-to-crate pushing, dash impacts, chain gap closure, and ULP separation.

use crate::engine::SfxEvent;
use crate::physics::{
    AABB, BOX_DASH_IMPULSE_BEAST, BOX_DASH_IMPULSE_WITCH, PUSH_SPEED_MULT_BEAST,
    PUSH_SPEED_MULT_WITCH, PushableBox,
};
use super::{BEAST_SPEED_MULT, Player, PlayerForm};

//------------[Append crates already touching flush along push direction to chain]-------------------
fn extend_flush_chain(crates: &[PushableBox], chain: &mut Vec<usize>, dir: f32) {
    while let Some(&curr_idx) = chain.last() {
        let curr_pos = crates[curr_idx].pos;
        let curr_size = crates[curr_idx].size;
        let mut next_flush = None;

        for (j, other) in crates.iter().enumerate() {
            if !other.active || chain.contains(&j) {
                continue;
            }
            if (other.pos.y - curr_pos.y).abs() >= 24.0 {
                continue;
            }
            let x_gap = if dir > 0.0 {
                other.pos.x - (curr_pos.x + curr_size.x)
            } else {
                curr_pos.x - (other.pos.x + other.size.x)
            };
            if (-1.0..=1e-4).contains(&x_gap) {
                next_flush = Some(j);
                break;
            }
        }

        if let Some(nxt) = next_flush {
            chain.push(nxt);
        } else {
            break;
        }
    }
}

//------------[Find distance from lead crate to closest blocking solid, void, or spike tile]-------------------
fn find_lead_obstacle_distance(
    lead_box: &AABB,
    dir: f32,
    solid_tiles: &[AABB],
    void_tiles: &[AABB],
    spike_tiles: &[AABB],
) -> f32 {
    let mut min_dist = f32::INFINITY;
    for tile in solid_tiles
        .iter()
        .chain(void_tiles.iter())
        .chain(spike_tiles.iter())
    {
        if !(lead_box.min.y < tile.max.y && lead_box.max.y > tile.min.y) {
            continue;
        }
        if dir > 0.0 && tile.min.x >= lead_box.max.x - 0.5 {
            min_dist = min_dist.min((tile.min.x - lead_box.max.x).max(0.0));
        } else if dir < 0.0 && tile.max.x <= lead_box.min.x + 0.5 {
            min_dist = min_dist.min((lead_box.min.x - tile.max.x).max(0.0));
        }
    }
    min_dist
}

//------------[Find closest non-chain crate ahead of the lead crate]-------------------
fn find_next_crate_ahead(
    crates: &[PushableBox],
    chain: &[usize],
    lead_idx: usize,
    lead_box: &AABB,
    dir: f32,
) -> Option<(usize, f32)> {
    let mut next_crate: Option<(usize, f32)> = None;
    for (j, other) in crates.iter().enumerate() {
        if !other.active || chain.contains(&j) {
            continue;
        }
        if (other.pos.y - crates[lead_idx].pos.y).abs() >= 24.0 {
            continue;
        }
        let dist = if dir > 0.0 && other.pos.x >= lead_box.max.x - 0.5 {
            (other.pos.x - lead_box.max.x).max(0.0)
        } else if dir < 0.0 && other.pos.x + other.size.x <= lead_box.min.x + 0.5 {
            (lead_box.min.x - (other.pos.x + other.size.x)).max(0.0)
        } else {
            continue;
        };
        if next_crate.is_none_or(|(_, best)| dist < best) {
            next_crate = Some((j, dist));
        }
    }
    next_crate
}

//------------[Snap trailing chain crates flush behind their leading neighbor]-------------------
fn snap_chain_flush(crates: &mut [PushableBox], chain: &[usize], dir: f32) {
    for k in (0..chain.len().saturating_sub(1)).rev() {
        let prev_i = chain[k];
        let next_i = chain[k + 1];
        crates[prev_i].pos.x = if dir > 0.0 {
            crates[next_i].pos.x - crates[prev_i].size.x
        } else {
            crates[next_i].pos.x + crates[next_i].size.x
        };
    }
}

impl Player {
    //------------[Resolve horizontal collision, dash impact, and chain pushing with crates]-------------------
    pub fn resolve_horizontal_crates(
        &mut self,
        sub_dt: f32,
        crates: &mut [PushableBox],
        solid_tiles: &[AABB],
        void_tiles: &[AABB],
        spike_tiles: &[AABB],
    ) {
        if crates.is_empty() {
            return;
        }

        let player_box = self.aabb();
        let mut hit_idx = None;
        for (i, krate) in crates.iter().enumerate() {
            if !krate.active {
                continue;
            }
            let c_box = krate.aabb();
            let vertical_overlap =
                self.pos.y < c_box.max.y && self.pos.y + self.size.y > c_box.min.y + 2.0;
            if vertical_overlap && player_box.overlaps(&c_box) {
                hit_idx = Some(i);
                break;
            }
        }

        let Some(hit_idx) = hit_idx else {
            return;
        };

        // 1. Dash impact: launch crate immediately and stop player flush outside crate edge
        if self.dash_timer > 0.0 {
            let dir = self.dash_dir.signum();
            let impulse = match self.form {
                PlayerForm::Beast => BOX_DASH_IMPULSE_BEAST,
                PlayerForm::Witch => BOX_DASH_IMPULSE_WITCH,
            };
            crates[hit_idx].vel.x = dir * impulse;
            if !self.dash_crate_sfx_played {
                self.pending_sfx.push(SfxEvent::CrateDash);
                self.dash_crate_sfx_played = true;
            }

            self.pos.x = if dir > 0.0 {
                crates[hit_idx].pos.x - self.size.x
            } else {
                crates[hit_idx].pos.x + crates[hit_idx].size.x
            };
            self.vel.x = 0.0;
            self.separate_horizontal_crates(crates, solid_tiles);
            return;
        }

        // 2. Normal pushing (chain pushing with 0.0 px gap closure and hazard blocking)
        let crate_center_x = crates[hit_idx].pos.x + crates[hit_idx].size.x * 0.5;
        let player_center_x = self.pos.x + self.size.x * 0.5;
        let pushing_into_crate = (self.vel.x > 0.0 && player_center_x < crate_center_x)
            || (self.vel.x < 0.0 && player_center_x > crate_center_x);

        if pushing_into_crate {
            let dir = self.vel.x.signum();
            let overlap = if dir > 0.0 {
                (self.pos.x + self.size.x) - crates[hit_idx].pos.x
            } else {
                (crates[hit_idx].pos.x + crates[hit_idx].size.x) - self.pos.x
            };

            if overlap > 0.0 {
                if self.grounded {
                    self.is_pushing_crate = true;
                }

                let (push_mult, speed_mult) = match self.form {
                    PlayerForm::Beast => (PUSH_SPEED_MULT_BEAST, BEAST_SPEED_MULT),
                    PlayerForm::Witch => (PUSH_SPEED_MULT_WITCH, 1.0),
                };
                let max_push_speed = 250.0 * speed_mult * push_mult;
                let mut remaining_disp = overlap.min(max_push_speed * sub_dt);
                let mut chain = vec![hit_idx];
                let mut total_moved = 0.0_f32;
                let mut blocked_by_obstacle = false;

                // Close gaps to trailing/leading crates sequentially so 0.0 px contact holds
                for _ in 0..=crates.len() {
                    extend_flush_chain(crates, &mut chain, dir);
                    let Some(&lead_idx) = chain.last() else {
                        break;
                    };
                    let lead_box = crates[lead_idx].aabb();
                    let min_wall_dist = find_lead_obstacle_distance(
                        &lead_box,
                        dir,
                        solid_tiles,
                        void_tiles,
                        spike_tiles,
                    );
                    let next_crate =
                        find_next_crate_ahead(crates, &chain, lead_idx, &lead_box, dir);

                    if min_wall_dist <= 1e-4 {
                        blocked_by_obstacle = true;
                        break;
                    }

                    if let Some((next_idx, crate_dist)) = next_crate
                        && crate_dist < min_wall_dist
                        && crate_dist <= remaining_disp
                    {
                        crates[lead_idx].pos.x = if dir > 0.0 {
                            crates[next_idx].pos.x - crates[lead_idx].size.x
                        } else {
                            crates[next_idx].pos.x + crates[next_idx].size.x
                        };
                        snap_chain_flush(crates, &chain, dir);
                        total_moved += crate_dist;
                        remaining_disp = (remaining_disp - crate_dist).max(0.0);
                        chain.push(next_idx);
                        continue;
                    }

                    let allowed = remaining_disp.min(min_wall_dist);
                    if allowed > 0.0 {
                        let signed_disp = dir * allowed;
                        for &c_idx in &chain {
                            crates[c_idx].pos.x += signed_disp;
                        }
                        snap_chain_flush(crates, &chain, dir);
                        total_moved += allowed;
                    }
                    if min_wall_dist - allowed <= 1e-4 && remaining_disp > allowed {
                        blocked_by_obstacle = true;
                    }
                    break;
                }

                let target_vel_x = if blocked_by_obstacle {
                    0.0
                } else {
                    dir * max_push_speed
                };
                for &c_idx in &chain {
                    crates[c_idx].vel.x = target_vel_x;
                }
                let first_idx = chain[0];
                self.pos.x = if dir > 0.0 {
                    crates[first_idx].pos.x - self.size.x
                } else {
                    crates[first_idx].pos.x + crates[first_idx].size.x
                };
                self.vel.x = target_vel_x;

                if total_moved > 0.01 {
                    self.pending_sfx.push(SfxEvent::CratePush);
                }
            }
        } else if self.vel.x == 0.0 {
            // Stationary contact: keep player outside crate edge without halting a sliding crate
            self.pos.x = if player_center_x < crate_center_x {
                crates[hit_idx].pos.x - self.size.x
            } else {
                crates[hit_idx].pos.x + crates[hit_idx].size.x
            };
            self.vel.x = 0.0;
        }

        // Guarantee zero residual horizontal overlap with active crates and solid walls
        self.separate_horizontal_crates(crates, solid_tiles);
    }

    //------------[Separate residual horizontal crate and solid wall overlaps]-------------------
    fn separate_horizontal_crates(&mut self, crates: &[PushableBox], solid_tiles: &[AABB]) {
        let mut player_box = self.aabb();

        for krate in crates {
            if !krate.active {
                continue;
            }
            let c_box = krate.aabb();
            let vertical_overlap =
                self.pos.y < c_box.max.y && self.pos.y + self.size.y > c_box.min.y + 2.0;
            if vertical_overlap && player_box.overlaps(&c_box) {
                self.push_out_horizontal_span(c_box.min.x, c_box.max.x, true);
                player_box = self.aabb();
            }
        }

        // Re-clamp against solid tiles so crate separation never embeds player into a wall
        for wall in solid_tiles {
            if player_box.overlaps(wall) {
                self.push_out_horizontal_span(wall.min.x, wall.max.x, false);
                player_box = self.aabb();
            }
        }
    }

    //------------[Push player out of horizontal span without f32 ULP overlap]-------------------
    fn push_out_horizontal_span(&mut self, min_x: f32, max_x: f32, only_zero_if_deep: bool) {
        let player_center_x = self.pos.x + self.size.x * 0.5;
        let span_center_x = (min_x + max_x) * 0.5;

        if player_center_x < span_center_x {
            let penetration = (self.pos.x + self.size.x) - min_x;
            self.pos.x = min_x - self.size.x;
            for _ in 0..4 {
                if self.pos.x + self.size.x <= min_x {
                    break;
                }
                self.pos.x = self.pos.x.next_down();
            }
            if (!only_zero_if_deep || penetration > 1e-3) && self.vel.x > 0.0 {
                self.vel.x = 0.0;
            }
        } else {
            let penetration = max_x - self.pos.x;
            self.pos.x = max_x;
            for _ in 0..4 {
                if self.pos.x >= max_x {
                    break;
                }
                self.pos.x = self.pos.x.next_up();
            }
            if (!only_zero_if_deep || penetration > 1e-3) && self.vel.x < 0.0 {
                self.vel.x = 0.0;
            }
        }
    }
}
