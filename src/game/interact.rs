//! World interaction queries, [W] prompt badges, and centered 512x288 note reading overlay.

use glam::Vec2;
use crate::engine::{Texture, WgpuRenderer};
use crate::map::{InteractiveKind, NoteObject, wrap_note_text};
use super::Game;

impl Game {
    //------------[Load optional background texture for note panel if present]-------------------
    pub(super) fn load_optional_note_texture(renderer: &WgpuRenderer) -> Option<Texture> {
        Texture::from_file(
            &renderer.device,
            &renderer.queue,
            "assets/ui/note_paper.png",
            &renderer.texture_bind_group_layout,
        )
        .ok()
    }

    //------------[Check whether a note panel is currently open]-------------------
    pub fn is_note_open(&self) -> bool {
        self.active_note.is_some()
    }

    //------------[Find closest note within interaction range of player]-------------------
    pub(super) fn find_nearby_note(&self) -> Option<usize> {
        let player_center = self.player.pos + self.player.size * 0.5;
        let mut best: Option<(usize, f32)> = None;
        for (idx, note) in self.map.notes.iter().enumerate() {
            let note_center = note.pos + note.size * 0.5;
            let dist = player_center.distance(note_center);
            if dist <= 36.0 && best.is_none_or(|(_, best_dist)| dist < best_dist) {
                best = Some((idx, dist));
            }
        }
        best.map(|(idx, _)| idx)
    }

    //------------[Find closest checkpoint within interaction range of player]-------------------
    pub(super) fn find_nearby_checkpoint(&self) -> Option<usize> {
        let player_center = self.player.pos + self.player.size * 0.5;
        let mut best: Option<(usize, f32)> = None;
        for (idx, item) in self.map.interactives.iter().enumerate() {
            if item.kind != InteractiveKind::Checkpoint {
                continue;
            }
            let item_center = item.pos + item.size * 0.5;
            let dist = player_center.distance(item_center);
            if dist < 36.0 && best.is_none_or(|(_, best_dist)| dist < best_dist) {
                best = Some((idx, dist));
            }
        }
        best.map(|(idx, _)| idx)
    }

    //------------[Draw compact [W] prompt badge centered above an interactive target]-------------------
    pub(super) fn draw_interact_badge(
        renderer: &mut WgpuRenderer,
        target_pos: Vec2,
        target_size: Vec2,
    ) {
        let label = "[W]";
        let scale = 0.75;
        let text_w = label.len() as f32 * 8.0 * scale;
        let text_h = 8.0 * scale;
        let pad_x = 4.0;
        let pad_y = 3.0;
        let badge_size = Vec2::new(text_w + pad_x * 2.0, text_h + pad_y * 2.0);
        let badge_pos = Vec2::new(
            target_pos.x + (target_size.x - badge_size.x) * 0.5,
            target_pos.y - badge_size.y - 4.0,
        );
        renderer.draw_debug_box(
            badge_pos,
            badge_size,
            [0.06, 0.06, 0.10, 0.88],
            [0.75, 0.75, 0.85, 0.90],
        );
        renderer.draw_debug_text(
            label,
            badge_pos + Vec2::new(pad_x, pad_y),
            [0.96, 0.96, 1.0, 1.0],
            scale,
        );
    }

    //------------[Render centered note reading panel fitted for 512x288 viewport]-------------------
    pub(super) fn render_note_overlay(&self, renderer: &mut WgpuRenderer, note: &NoteObject) {
        renderer.set_camera(Vec2::ZERO, self.viewport_size);
        // Darken background identically to pause overlay
        renderer.draw_quad(Vec2::ZERO, self.viewport_size, [0.0, 0.0, 0.0, 0.65]);

        // Fit panel with balanced margins inside 512x288 (408x228 -> 52 px side, 30 px top/bottom)
        let panel_w = (self.viewport_size.x - 104.0).clamp(240.0, 408.0);
        let panel_h = (self.viewport_size.y - 60.0).clamp(160.0, 228.0);
        let panel_pos = (self.viewport_size - Vec2::new(panel_w, panel_h)) * 0.5;

        // Draw optional paper texture if present, otherwise draw dark framed panel
        let (text_color, title_color, footer_color) = if let Some(tex) = &self.note_paper_texture {
            renderer.draw_sprite(panel_pos, Vec2::new(panel_w, panel_h), tex);
            (
                [0.12, 0.10, 0.08, 1.0],
                [0.24, 0.12, 0.05, 1.0],
                [0.28, 0.22, 0.18, 0.90],
            )
        } else {
            renderer.draw_debug_box(
                panel_pos,
                Vec2::new(panel_w, panel_h),
                [0.07, 0.07, 0.10, 0.94],
                [0.42, 0.42, 0.52, 0.90],
            );
            (
                [0.92, 0.92, 0.96, 1.0],
                [0.95, 0.85, 0.55, 1.0],
                [0.65, 0.65, 0.75, 0.85],
            )
        };

        let pad_x = 18.0;
        let usable_w = panel_w - pad_x * 2.0;

        let title_trimmed = note.title.trim();
        let body_start_y = if !title_trimmed.is_empty() {
            let title_scale = 1.0;
            let max_title_chars = (usable_w / (8.0 * title_scale)).floor().max(1.0) as usize;
            let display_title: String = title_trimmed.chars().take(max_title_chars).collect();
            let title_w = display_title.chars().count() as f32 * 8.0 * title_scale;
            let title_x = panel_pos.x + (panel_w - title_w) * 0.5;
            renderer.draw_debug_text(
                &display_title,
                Vec2::new(title_x, panel_pos.y + 14.0),
                title_color,
                title_scale,
            );
            panel_pos.y + 34.0
        } else {
            panel_pos.y + 18.0
        };

        let footer = "[W / SPACE / ESC] CLOSE";
        let footer_scale = 0.75;
        let footer_w = footer.len() as f32 * 8.0 * footer_scale;
        let footer_y = panel_pos.y + panel_h - 16.0;
        renderer.draw_debug_text(
            footer,
            Vec2::new(panel_pos.x + (panel_w - footer_w) * 0.5, footer_y),
            footer_color,
            footer_scale,
        );

        let body_scale = 0.80;
        let line_step = 11.0;
        let max_chars = (usable_w / (8.0 * body_scale)).floor().max(1.0) as usize;
        let max_lines = ((footer_y - 8.0 - body_start_y) / line_step)
            .floor()
            .max(1.0) as usize;

        let wrapped = wrap_note_text(&note.text, max_chars);
        for (i, line) in wrapped.into_iter().take(max_lines).enumerate() {
            if line.is_empty() {
                continue;
            }
            let line_y = body_start_y + i as f32 * line_step;
            renderer.draw_debug_text(
                &line,
                Vec2::new(panel_pos.x + pad_x, line_y),
                text_color,
                body_scale,
            );
        }
    }
}
