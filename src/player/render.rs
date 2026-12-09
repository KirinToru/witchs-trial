use glam::Vec2;
use crate::engine::WgpuRenderer;
use super::{Player, PlayerState};

const SPRITE_CELL_SIZE: f32 = 36.0;
const SPRITE_SHEET_COLS: f32 = 4.0;
const SPRITE_SHEET_ROWS: f32 = 10.0;
pub const PLAYER_SPRITE_RENDER_SIZE: f32 = 40.0;

// Measured opaque pixel bounds (min_x, max_x, max_y) inside each 36x36 cell of 4x10 spritesheet.png.
// Cols 0/1 = right/left movement (idle/walk/run); cols 2/3 = right/left actions (jump/fall/dash/wall/push).
// Row 1 col 1 is empty in the PNG and mirrors row 1 col 0 horizontally (35-23..35-6 = 12..29).
const CELL_BOUNDS: [[(u8, u8, u8); 4]; 10] = [
    [(6, 22, 35), (10, 26, 35), (7, 27, 35), (7, 27, 35)],   // row 0: idle1 | jumpprep
    [(6, 23, 35), (12, 29, 35), (9, 27, 32), (9, 27, 32)],   // row 1: idle2 | jump
    [(6, 22, 35), (8, 25, 35), (9, 29, 33), (9, 29, 33)],    // row 2: walk1 | fall
    [(6, 22, 35), (8, 24, 35), (3, 31, 35), (4, 32, 35)],    // row 3: walk2 | dash1
    [(9, 32, 35), (6, 29, 35), (0, 35, 35), (0, 35, 35)],    // row 4: run1  | dash2
    [(6, 31, 35), (5, 30, 35), (17, 35, 34), (0, 18, 34)],   // row 5: run2  | wallslide
    [(6, 29, 35), (7, 30, 35), (13, 35, 35), (0, 22, 35)],   // row 6: run3  | push1
    [(9, 30, 35), (7, 28, 35), (13, 35, 35), (0, 22, 35)],   // row 7: run4  | push2
    [(5, 30, 35), (6, 31, 35), (0, 35, 35), (0, 35, 35)],    // row 8: run5  | empty
    [(6, 31, 35), (6, 31, 35), (0, 35, 35), (0, 35, 35)],    // row 9: run6  | empty
];

//------------[Compute sprite UV coordinates for 4x10 heterochromia sheet]-------------------
pub(crate) fn compute_sprite_uv(
    state: PlayerState,
    anim_frame: usize,
    facing: f32,
) -> (f32, f32, f32, f32) {
    let (col_base, row, _) = state.frame_params(anim_frame);
    let is_left = facing < 0.0;

    // Closed-eye idle blink (col 0, row 1) has no col 1 art, so mirror col 0 UV horizontally when left.
    // All other cells pick col_base (right/blue eye) or col_base + 1 (left/red eye) without UV flip.
    let (col, flip_uv_x) = if col_base == 0 && row == 1 {
        (0.0, is_left)
    } else {
        ((col_base + usize::from(is_left)) as f32, false)
    };

    let mut u0 = col / SPRITE_SHEET_COLS;
    let mut u1 = (col + 1.0) / SPRITE_SHEET_COLS;
    if flip_uv_x {
        std::mem::swap(&mut u0, &mut u1);
    }

    let v0 = row as f32 / SPRITE_SHEET_ROWS;
    let v1 = (row as f32 + 1.0) / SPRITE_SHEET_ROWS;

    (u0, u1, v0, v1)
}

//------------[Get measured opaque bounds in continuous cell pixel units]-------------------
pub(crate) fn cell_opaque_bounds(
    state: PlayerState,
    anim_frame: usize,
    facing: f32,
) -> (f32, f32, f32) {
    let (col_base, row, _) = state.frame_params(anim_frame);
    let col = col_base + usize::from(facing < 0.0);
    let (min_x, max_x, max_y) = CELL_BOUNDS[row][col];
    (min_x as f32, (max_x + 1) as f32, (max_y + 1) as f32)
}

//------------[Compute world-space render rectangle from measured frame bounds]-------------------
pub(crate) fn compute_sprite_render_rect(
    collider_pos: Vec2,
    collider_size: Vec2,
    state: PlayerState,
    anim_frame: usize,
    facing: f32,
) -> (Vec2, Vec2) {
    let scale = PLAYER_SPRITE_RENDER_SIZE / SPRITE_CELL_SIZE;
    let render_size = Vec2::splat(PLAYER_SPRITE_RENDER_SIZE);
    let (left_px, right_px, bottom_px) = cell_opaque_bounds(state, anim_frame, facing);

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

        // Scale and align visible sprite silhouette against the 18x26 collider
        let (render_pos, render_size) = compute_sprite_render_rect(
            interp_pos,
            self.size,
            self.state,
            self.anim_frame,
            render_facing,
        );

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

