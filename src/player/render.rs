use glam::Vec2;
use crate::engine::WgpuRenderer;
use super::{Player, PlayerState};

//------------[Compute sprite UV coordinates for 2x14 heterochromia sheet]-------------------
pub(crate) fn compute_sprite_uv(
    state: PlayerState,
    anim_frame: usize,
    facing: f32,
) -> (f32, f32, f32, f32) {
    let (row, _) = state.frame_params(anim_frame);
    let total_cols = 2.0;
    let total_rows = 14.0;

    // Row 1 (closed eyes) only exists in col 0, so flip UV horizontally when facing left.
    // All other rows pick col 0 (right/blue eye) or col 1 (left/red eye) without UV flip.
    let (col, flip_uv_x) = if row == 1 {
        (0.0, facing < 0.0)
    } else {
        let col = if facing < 0.0 { 1.0 } else { 0.0 };
        (col, false)
    };

    let mut u0 = col / total_cols;
    let mut u1 = (col + 1.0) / total_cols;
    if flip_uv_x {
        std::mem::swap(&mut u0, &mut u1);
    }

    let v0 = row as f32 / total_rows;
    let v1 = (row as f32 + 1.0) / total_rows;

    (u0, u1, v0, v1)
}

impl Player {
    //------------[Render player sprite with sub-frame interpolation]-------------------
    pub fn render(&self, renderer: &mut WgpuRenderer, alpha: f32) {
        // Invulnerability flicker: skip rendering sprite on alternating intervals
        if self.invuln_timer > 0.0 {
            let flicker_phase = (self.invuln_timer / 0.09) as u32;
            if flicker_phase % 2 == 1 {
                return;
            }
        }

        // Facing direction (hands face into touched wall during WallSlide)
        let render_facing = if self.state == PlayerState::WallSlide {
            if self.walled_left {
                -1.0
            } else {
                1.0
            }
        } else {
            self.facing
        };

        let (u0, u1, v0, v1) = compute_sprite_uv(self.state, self.anim_frame, render_facing);

        // Interpolate player position between previous and current physics tick
        let interp_pos = self.prev_pos.lerp(self.pos, alpha);

        // Center 36x36 sprite over 18x26 collider
        let render_pos = interp_pos + Vec2::new(-9.0, -10.0);
        let render_size = Vec2::new(36.0, 36.0);

        // Form and state tint
        let base_tint = match self.form {
            super::PlayerForm::Beast => [1.0, 0.25, 0.25, 1.0],
            super::PlayerForm::Witch => [1.0, 1.0, 1.0, 1.0],
        };

        let tint = match self.state {
            PlayerState::DashFreeze => [1.9, 1.9, 1.9, 1.0], // Impact flash
            PlayerState::Dash => {
                if self.form == super::PlayerForm::Beast {
                    [1.9, 0.5, 0.5, 0.95]
                } else {
                    [0.7, 1.3, 1.9, 0.95] // Motion tint
                }
            }
            PlayerState::WallSlide => {
                if self.form == super::PlayerForm::Beast {
                    [1.0, 0.35, 0.35, 1.0]
                } else {
                    [1.0, 0.95, 0.9, 1.0]
                }
            }
            _ => base_tint,
        };

        if let Some(spritesheet) = &self.spritesheet {
            renderer.draw_texture_rect(
                render_pos,
                render_size,
                Vec2::new(u0, v0),
                Vec2::new(u1, v1),
                spritesheet.id,
                &spritesheet.bind_group,
                tint,
            );
        }
    }
}

