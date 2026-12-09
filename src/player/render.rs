//! Player sprite strip UV computation, alpha-bounds alignment, and interpolated rendering.

use glam::Vec2;
use crate::engine::WgpuRenderer;
use super::sprites::{AnimClipMeta, CellBounds, SPRITE_CELL_SIZE};
use super::{Player, PlayerForm, PlayerState};

pub const PLAYER_SPRITE_RENDER_SIZE: f32 = 40.0;

//------------[Compute strip UV coordinates and active cell bounds with automatic left fallback]-------------------
pub(crate) fn compute_strip_uv(
    meta: &AnimClipMeta,
    anim_frame: usize,
    facing: f32,
) -> (f32, f32, f32, f32, CellBounds) {
    let frame_count = meta.frame_count.max(1);
    let col = anim_frame.min(frame_count - 1);
    let total_cols = frame_count as f32;
    let total_rows = if meta.has_left_row { 2.0 } else { 1.0 };

    let default_bounds = CellBounds {
        min_x: 0,
        max_x: (SPRITE_CELL_SIZE - 1) as u8,
        max_y: (SPRITE_CELL_SIZE - 1) as u8,
        empty: false,
    };
    let right_bounds = meta.right_bounds.get(col).copied().unwrap_or(default_bounds);

    // Row 0 holds right-facing frames; row 1 holds optional left-facing heterochromia frames.
    // When facing left on a 1-row strip or empty row-1 cell (e.g. idle2), mirror row 0 UV and bounds.
    let (row, flip_uv_x, bounds) = if facing >= 0.0 {
        (0.0, false, right_bounds)
    } else if meta.has_left_row
        && let Some(left_b) = meta.left_bounds.get(col).copied()
        && !left_b.empty
    {
        (1.0, false, left_b)
    } else {
        (0.0, true, right_bounds.mirrored_x(SPRITE_CELL_SIZE))
    };

    let mut u0 = col as f32 / total_cols;
    let mut u1 = (col as f32 + 1.0) / total_cols;
    if flip_uv_x {
        std::mem::swap(&mut u0, &mut u1);
    }

    let v0 = row / total_rows;
    let v1 = (row + 1.0) / total_rows;

    (u0, u1, v0, v1, bounds)
}

//------------[Compute world-space render rectangle from measured cell alpha bounds]-------------------
pub(crate) fn compute_sprite_render_rect(
    collider_pos: Vec2,
    collider_size: Vec2,
    state: PlayerState,
    bounds: CellBounds,
    facing: f32,
) -> (Vec2, Vec2) {
    let scale = PLAYER_SPRITE_RENDER_SIZE / SPRITE_CELL_SIZE as f32;
    let render_size = Vec2::splat(PLAYER_SPRITE_RENDER_SIZE);
    let left_px = bounds.min_x as f32;
    let right_px = (bounds.max_x as u32 + 1) as f32;
    let bottom_px = (bounds.max_y as u32 + 1) as f32;

    // Align bottom of visible feet strictly to bottom edge of player collider
    let render_y = collider_pos.y + collider_size.y - bottom_px * scale;

    // Align front/wall contact edge flush in Push and WallSlide; center mass elsewhere
    let render_x = match state {
        PlayerState::Push | PlayerState::WallSlide => {
            if facing >= 0.0 {
                collider_pos.x + collider_size.x - right_px * scale
            } else {
                collider_pos.x - left_px * scale
            }
        }
        _ => {
            let mid_px = (left_px + right_px) * 0.5;
            collider_pos.x + collider_size.x * 0.5 - mid_px * scale
        }
    };

    (Vec2::new(render_x, render_y), render_size)
}

impl Player {
    //------------[Render player sprite strip with sub-frame interpolation and optional Beast override]-------------------
    pub fn render(&self, renderer: &mut WgpuRenderer, alpha: f32) {
        // Invulnerability flicker: skip rendering sprite on alternating intervals
        if self.invuln_timer > 0.0 {
            let flicker_phase = (self.invuln_timer / 0.09) as u32;
            if flicker_phase % 2 == 1 {
                return;
            }
        }

        let Some(sprites) = &self.sprites else {
            return;
        };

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

        let (clip, uses_beast_override) = sprites.resolve_clip(self.form, self.state);
        let (u0, u1, v0, v1, bounds) = compute_strip_uv(&clip.meta, self.anim_frame, render_facing);

        // Interpolate player position between previous and current physics tick
        let interp_pos = self.prev_pos.lerp(self.pos, alpha);

        // Scale and align visible sprite silhouette against the 18x26 collider
        let (render_pos, render_size) = compute_sprite_render_rect(
            interp_pos,
            self.size,
            self.state,
            bounds,
            render_facing,
        );

        // Apply red fallback tint only when Beast uses Witch art (dedicated beast/*.png draws untinted)
        let apply_beast_tint = self.form == PlayerForm::Beast && !uses_beast_override;
        let base_tint = if apply_beast_tint {
            [1.0, 0.25, 0.25, 1.0]
        } else {
            [1.0, 1.0, 1.0, 1.0]
        };

        let tint = match self.state {
            PlayerState::DashFreeze => [1.9, 1.9, 1.9, 1.0],
            PlayerState::Dash => {
                if apply_beast_tint {
                    [1.9, 0.5, 0.5, 0.95]
                } else {
                    [0.7, 1.3, 1.9, 0.95]
                }
            }
            PlayerState::WallSlide => {
                if apply_beast_tint {
                    [1.0, 0.35, 0.35, 1.0]
                } else {
                    [1.0, 0.95, 0.9, 1.0]
                }
            }
            _ => base_tint,
        };

        renderer.draw_texture_rect(
            render_pos,
            render_size,
            Vec2::new(u0, v0),
            Vec2::new(u1, v1),
            clip.texture.id,
            &clip.texture.bind_group,
            tint,
        );
    }
}
