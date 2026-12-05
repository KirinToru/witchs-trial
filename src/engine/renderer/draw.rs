//! 2D batch geometry helpers for quads, sprites, outlines, and bitmap debug text.

use glam::Vec2;
use crate::engine::Texture;
use super::WgpuRenderer;
use super::types::{DrawBatch, RenderPhase, Vertex};

impl WgpuRenderer {
    //------------[Push quad vertices and extend matching draw batch]-------------------
    fn push_quad(
        &mut self,
        v0: Vertex,
        v1: Vertex,
        v2: Vertex,
        v3: Vertex,
        texture_id: usize,
        texture_bind_group: &wgpu::BindGroup,
    ) {
        let start_vertex = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&[v0, v1, v2, v0, v2, v3]);

        let batches = match self.phase {
            RenderPhase::World => &mut self.world_batches,
            RenderPhase::Overlay => &mut self.overlay_batches,
            RenderPhase::Ui => &mut self.ui_batches,
        };

        // Only merge consecutive quads that share both texture and active camera space
        if let Some(last) = batches
            .last_mut()
            .filter(|b| b.texture_id == texture_id && b.use_ui_camera == self.active_camera_is_ui)
        {
            last.count += 6;
        } else {
            batches.push(DrawBatch {
                texture_id,
                start_vertex,
                count: 6,
                bind_group: texture_bind_group.clone(),
                use_ui_camera: self.active_camera_is_ui,
            });
        }
    }

    //------------[Draw axis-aligned textured quad]-------------------
    // Public draw API kept flat for zero-overhead sprite and tile calls
    #[allow(clippy::too_many_arguments)]
    pub fn draw_texture_rect(
        &mut self,
        pos: Vec2,
        size: Vec2,
        uv_min: Vec2,
        uv_max: Vec2,
        texture_id: usize,
        texture_bind_group: &wgpu::BindGroup,
        tint: [f32; 4],
    ) {
        let screen_pos = pos - self.active_camera_pos;
        let x0 = screen_pos.x;
        let y0 = screen_pos.y;
        let x1 = screen_pos.x + size.x;
        let y1 = screen_pos.y + size.y;

        let v0 = Vertex { position: [x0, y0], uv: [uv_min.x, uv_min.y], color: tint };
        let v1 = Vertex { position: [x1, y0], uv: [uv_max.x, uv_min.y], color: tint };
        let v2 = Vertex { position: [x1, y1], uv: [uv_max.x, uv_max.y], color: tint };
        let v3 = Vertex { position: [x0, y1], uv: [uv_min.x, uv_max.y], color: tint };

        self.push_quad(v0, v1, v2, v3, texture_id, texture_bind_group);
    }

    //------------[Draw rotated and scaled textured quad]-------------------
    // Public draw API kept flat for zero-overhead tile rendering
    #[allow(clippy::too_many_arguments)]
    pub fn draw_texture_rect_rotated(
        &mut self,
        pos: Vec2,
        size: Vec2,
        rot_deg: f32,
        scale: Vec2,
        uv_min: Vec2,
        uv_max: Vec2,
        texture_id: usize,
        texture_bind_group: &wgpu::BindGroup,
        tint: [f32; 4],
    ) {
        let screen_pos = pos - self.active_camera_pos;
        let (p0, p1, p2, p3) = if rot_deg == 0.0 && scale.x == 1.0 && scale.y == 1.0 {
            (
                [screen_pos.x, screen_pos.y],
                [screen_pos.x + size.x, screen_pos.y],
                [screen_pos.x + size.x, screen_pos.y + size.y],
                [screen_pos.x, screen_pos.y + size.y],
            )
        } else {
            let center = screen_pos + size * 0.5;
            let hw = size.x * 0.5 * scale.x;
            let hh = size.y * 0.5 * scale.y;

            let rad = rot_deg.to_radians();
            let cos_a = rad.cos();
            let sin_a = rad.sin();

            let rotate = |lx: f32, ly: f32| -> [f32; 2] {
                [
                    center.x + lx * cos_a - ly * sin_a,
                    center.y + lx * sin_a + ly * cos_a,
                ]
            };

            (
                rotate(-hw, -hh),
                rotate(hw, -hh),
                rotate(hw, hh),
                rotate(-hw, hh),
            )
        };

        let v0 = Vertex { position: p0, uv: [uv_min.x, uv_min.y], color: tint };
        let v1 = Vertex { position: p1, uv: [uv_max.x, uv_min.y], color: tint };
        let v2 = Vertex { position: p2, uv: [uv_max.x, uv_max.y], color: tint };
        let v3 = Vertex { position: p3, uv: [uv_min.x, uv_max.y], color: tint };

        self.push_quad(v0, v1, v2, v3, texture_id, texture_bind_group);
    }

    //------------[Draw solid color quad]-------------------
    pub fn draw_quad(&mut self, pos: Vec2, size: Vec2, color: [f32; 4]) {
        let screen_pos = pos - self.active_camera_pos;
        let x0 = screen_pos.x;
        let y0 = screen_pos.y;
        let x1 = screen_pos.x + size.x;
        let y1 = screen_pos.y + size.y;

        let v0 = Vertex { position: [x0, y0], uv: [0.0, 0.0], color };
        let v1 = Vertex { position: [x1, y0], uv: [1.0, 0.0], color };
        let v2 = Vertex { position: [x1, y1], uv: [1.0, 1.0], color };
        let v3 = Vertex { position: [x0, y1], uv: [0.0, 1.0], color };

        let tex_id = self.default_white.id;
        let bind_group = self.default_white.bind_group.clone();
        self.push_quad(v0, v1, v2, v3, tex_id, &bind_group);
    }

    //------------[Draw full textured sprite]-------------------
    pub fn draw_sprite(&mut self, pos: Vec2, size: Vec2, texture: &Texture) {
        self.draw_texture_rect(
            pos,
            size,
            Vec2::ZERO,
            Vec2::ONE,
            texture.id,
            &texture.bind_group,
            [1.0, 1.0, 1.0, 1.0],
        );
    }

    //------------[Draw rectangle border outline]-------------------
    pub fn draw_rect_outline(&mut self, pos: Vec2, size: Vec2, thickness: f32, color: [f32; 4]) {
        self.draw_quad(pos, Vec2::new(size.x, thickness), color);
        self.draw_quad(
            Vec2::new(pos.x, pos.y + size.y - thickness),
            Vec2::new(size.x, thickness),
            color,
        );
        self.draw_quad(pos, Vec2::new(thickness, size.y), color);
        self.draw_quad(
            Vec2::new(pos.x + size.x - thickness, pos.y),
            Vec2::new(thickness, size.y),
            color,
        );
    }

    //------------[Draw filled box with 1 px outline]-------------------
    pub fn draw_debug_box(
        &mut self,
        pos: Vec2,
        size: Vec2,
        fill_color: [f32; 4],
        outline_color: [f32; 4],
    ) {
        self.draw_quad(pos, size, fill_color);
        self.draw_rect_outline(pos, size, 1.0, outline_color);
    }

    //------------[Measure rendered pixel bounds of debug text string]-------------------
    pub fn measure_debug_text(text: &str, scale: f32) -> Vec2 {
        let glyph_w = 8.0 * scale;
        let glyph_h = 8.0 * scale;
        let line_step = glyph_h + 2.0;

        let mut max_chars = 0usize;
        let mut line_count = 0usize;
        for line in text.split('\n') {
            max_chars = max_chars.max(line.chars().count());
            line_count += 1;
        }

        if line_count == 0 || max_chars == 0 {
            return Vec2::ZERO;
        }

        Vec2::new(
            max_chars as f32 * glyph_w,
            (line_count - 1) as f32 * line_step + glyph_h,
        )
    }

    //------------[Draw multi-line ASCII bitmap text]-------------------
    pub fn draw_debug_text(&mut self, text: &str, start_pos: Vec2, color: [f32; 4], scale: f32) {
        let glyph_w = 8.0 * scale;
        let glyph_h = 8.0 * scale;
        let tex_id = self.debug_font_texture.id;
        let bind_group = self.debug_font_texture.bind_group.clone();

        let mut cursor_x = start_pos.x;
        let mut cursor_y = start_pos.y;

        for ch in text.chars() {
            if ch == '\n' {
                cursor_x = start_pos.x;
                cursor_y += glyph_h + 2.0;
                continue;
            }

            let ascii_code = ch as u32;
            if (32..128).contains(&ascii_code) {
                let col = (ascii_code % 16) as f32;
                let row = (ascii_code / 16) as f32;

                let u0 = col / 16.0;
                let u1 = (col + 1.0) / 16.0;
                let v0 = row / 8.0;
                let v1 = (row + 1.0) / 8.0;

                self.draw_texture_rect(
                    Vec2::new(cursor_x, cursor_y),
                    Vec2::new(glyph_w, glyph_h),
                    Vec2::new(u0, v0),
                    Vec2::new(u1, v1),
                    tex_id,
                    &bind_group,
                    color,
                );
            }

            cursor_x += glyph_w;
        }
    }
}
