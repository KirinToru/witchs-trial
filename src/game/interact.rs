//! World interaction queries, [W] prompt badges, and centered 512x288 note reading overlay.

use glam::Vec2;
use crate::engine::{Texture, WgpuRenderer};
use crate::map::{InteractiveKind, NoteObject, wrap_note_text};
use super::Game;
use super::npc::CAT_INTERACT_RADIUS;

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

    //------------[Check whether any CatNpc currently has visible floating speech text]-------------------
    pub(super) fn has_active_cat_speech(&self) -> bool {
        self.cats
            .iter()
            .any(|cat| cat.speech_text.is_some() && cat.speech_timer > 0.0)
    }

    //------------[Check whether any checkpoint Saved popup is currently visible]-------------------
    pub(super) fn has_active_saved_popup(&self) -> bool {
        self.saved_popups
            .iter()
            .any(|popup| popup.timer > 0.0 && popup.duration > 0.0)
    }

    //------------[Check whether a checkpoint already has an active Saved popup above it]-------------------
    pub(super) fn has_saved_popup_at(&self, pos: Vec2) -> bool {
        self.saved_popups
            .iter()
            .any(|popup| popup.timer > 0.0 && (popup.pos - pos).length_squared() < 1.0)
    }

    //------------[Find closest traversable door within interaction range of player]-------------------
    pub(super) fn find_nearby_door(&self) -> Option<usize> {
        let player_center = self.player.pos + self.player.size * 0.5;
        let mut best: Option<(usize, f32)> = None;
        for (idx, door) in self.map.doors.iter().enumerate() {
            if door.target_map.is_empty() {
                continue;
            }
            let door_center = door.pos + door.size * 0.5;
            let dist = player_center.distance(door_center);
            if dist <= 36.0 && best.is_none_or(|(_, best_dist)| dist < best_dist) {
                best = Some((idx, dist));
            }
        }
        best.map(|(idx, _)| idx)
    }

    //------------[Find closest CatNpc within interaction range of player]-------------------
    pub(super) fn find_nearby_cat(&self) -> Option<usize> {
        let player_center = self.player.pos + self.player.size * 0.5;
        let mut best: Option<(usize, f32)> = None;
        for (idx, cat) in self.cats.iter().enumerate() {
            let cat_center = cat.pos + cat.size * 0.5;
            let dist = player_center.distance(cat_center);
            if dist <= CAT_INTERACT_RADIUS && best.is_none_or(|(_, best_dist)| dist < best_dist) {
                best = Some((idx, dist));
            }
        }
        best.map(|(idx, _)| idx)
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
            if dist <= 36.0 && best.is_none_or(|(_, best_dist)| dist < best_dist) {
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

    //------------[Render rising and fading floating speech text above speaking CatNpc entities]-------------------
    pub(super) fn render_cat_speech_overlays(&self, renderer: &mut WgpuRenderer, alpha: f32) {
        let interp_camera = self.prev_camera_pos.lerp(self.camera_pos, alpha);
        renderer.set_camera(interp_camera, self.viewport_size);

        let scale = 0.75;
        for cat in &self.cats {
            let Some(text) = &cat.speech_text else {
                continue;
            };
            if cat.speech_timer <= 0.0 || cat.speech_duration <= 0.0 {
                continue;
            }

            let progress = (1.0 - (cat.speech_timer / cat.speech_duration)).clamp(0.0, 1.0);
            // Hold full opacity during first half, then fade smoothly to zero in second half
            let text_alpha = if progress <= 0.5 {
                1.0
            } else {
                ((1.0 - progress) * 2.0).clamp(0.0, 1.0)
            };
            if text_alpha <= 0.01 {
                continue;
            }

            let rise_px = progress * 18.0;
            let text_size = WgpuRenderer::measure_debug_text(text, scale);
            let text_x = cat.pos.x + (cat.size.x - text_size.x) * 0.5;
            let text_y = cat.pos.y - text_size.y - 4.0 - rise_px;

            // Subtle dark drop shadow keeps speech text crisp over bright tiles and dark rooms alike
            renderer.draw_debug_text(
                text,
                Vec2::new(text_x + 1.0, text_y + 1.0),
                [0.04, 0.04, 0.08, text_alpha * 0.85],
                scale,
            );
            renderer.draw_debug_text(
                text,
                Vec2::new(text_x, text_y),
                [0.98, 0.96, 0.90, text_alpha],
                scale,
            );
        }
    }

    //------------[Render rising and fading floating Saved text above activated checkpoints]-------------------
    pub(super) fn render_saved_popups(&self, renderer: &mut WgpuRenderer, alpha: f32) {
        let interp_camera = self.prev_camera_pos.lerp(self.camera_pos, alpha);
        renderer.set_camera(interp_camera, self.viewport_size);

        let label = "Saved";
        let scale = 0.75;
        let text_size = WgpuRenderer::measure_debug_text(label, scale);

        for popup in &self.saved_popups {
            if popup.timer <= 0.0 || popup.duration <= 0.0 {
                continue;
            }

            let progress = (1.0 - (popup.timer / popup.duration)).clamp(0.0, 1.0);
            // Hold full opacity during first half, then fade smoothly to zero in second half
            let text_alpha = if progress <= 0.5 {
                1.0
            } else {
                ((1.0 - progress) * 2.0).clamp(0.0, 1.0)
            };
            if text_alpha <= 0.01 {
                continue;
            }

            let rise_px = progress * 18.0;
            let text_x = popup.pos.x + (popup.size.x - text_size.x) * 0.5;
            let text_y = popup.pos.y - text_size.y - 4.0 - rise_px;

            // Subtle dark drop shadow keeps Saved text crisp in dark rooms and over bright tiles
            renderer.draw_debug_text(
                label,
                Vec2::new(text_x + 1.0, text_y + 1.0),
                [0.04, 0.04, 0.08, text_alpha * 0.85],
                scale,
            );
            renderer.draw_debug_text(
                label,
                Vec2::new(text_x, text_y),
                [0.82, 1.0, 0.72, text_alpha],
                scale,
            );
        }
    }
}
