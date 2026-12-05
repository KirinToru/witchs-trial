//! World rendering, diagnostic collider overlays, and compact F3 telemetry HUD.

use glam::Vec2;
use crate::engine::{UI_VIEWPORT_SIZE, WgpuRenderer};
use crate::physics::AABB;
use crate::player::PlayerForm;
use super::Game;

impl Game {
    //------------[Render full game frame with optional F3 overlay]-------------------
    pub fn render(&self, renderer: &mut WgpuRenderer, alpha: f32) {
        self.render_world(renderer, alpha);
        if self.debug_mode {
            renderer.begin_ui_phase();
            self.render_ui(renderer, alpha);
        }
    }

    //------------[Render world layer subject to PSX post-processing]-------------------
    pub fn render_world(&self, renderer: &mut WgpuRenderer, alpha: f32) {
        let interp_camera = self.prev_camera_pos.lerp(self.camera_pos, alpha);
        renderer.set_camera(interp_camera, self.viewport_size);

        // Background tiled seamlessly across the 512x288 viewport
        let bg_tile_size = 64.0;
        let uv_max = self.viewport_size / bg_tile_size;
        renderer.draw_texture_rect(
            interp_camera,
            self.viewport_size,
            Vec2::ZERO,
            uv_max,
            self.bg_texture.id,
            &self.bg_texture.bind_group,
            [0.85, 0.85, 0.95, 1.0],
        );

        // Map geometry (technical ts_main tiles hidden unless F3 debug is enabled)
        self.map
            .render(renderer, interp_camera, self.viewport_size, self.debug_mode);

        // Pushable crates
        for krate in &self.crates {
            if krate.active {
                let interp_pos = krate.prev_pos.lerp(krate.pos, alpha);
                renderer.draw_quad(interp_pos, krate.size, [0.55, 0.35, 0.18, 1.0]);
                renderer.draw_rect_outline(interp_pos, krate.size, 1.5, [0.28, 0.16, 0.07, 1.0]);
            }
        }

        self.player.render(renderer, alpha);

        // Blackout restart fade rendered in world phase so PSX post-processing applies
        if self.fade_alpha > 0.005 {
            renderer.draw_quad(
                interp_camera,
                self.viewport_size,
                [0.0, 0.0, 0.0, self.fade_alpha],
            );
        }

        // Draw [W] prompts over nearby notes and checkpoints while no note is open
        if self.active_note.is_none() {
            if let Some(note) = self.nearby_note.and_then(|idx| self.map.notes.get(idx)) {
                Self::draw_interact_badge(renderer, note.pos, note.size);
            }
            if let Some(item) = self
                .nearby_checkpoint
                .and_then(|idx| self.map.interactives.get(idx))
            {
                Self::draw_interact_badge(renderer, item.pos, item.size);
            }
        }

        // Draw dimmed reading panel on top of world when a note is open
        if let Some(note) = self.active_note.and_then(|idx| self.map.notes.get(idx)) {
            self.render_note_overlay(renderer, note);
        }
    }

    //------------[Render crisp F3 overlays and telemetry HUD without PSX shader]-------------------
    pub fn render_ui(&self, renderer: &mut WgpuRenderer, alpha: f32) {
        if !self.debug_mode {
            return;
        }

        let interp_camera = self.prev_camera_pos.lerp(self.camera_pos, alpha);
        // 1. Draw world-space colliders and probes in 512x288 world space
        renderer.set_camera(interp_camera, self.viewport_size);
        self.render_debug_world_overlays(renderer, interp_camera, alpha);

        // 2. Draw compact F3 HUD text box in 640x360 UI space so text never clips or mixes spaces
        renderer.set_camera(Vec2::ZERO, UI_VIEWPORT_SIZE);
        self.render_debug_hud_panel(renderer);
    }

    //------------[Draw debug boxes for all visible colliders in a slice]-------------------
    fn draw_debug_aabbs(
        renderer: &mut WgpuRenderer,
        view_box: &AABB,
        aabbs: &[AABB],
        fill: [f32; 4],
        outline: [f32; 4],
    ) {
        for rect in aabbs {
            if view_box.overlaps(rect) {
                renderer.draw_debug_box(rect.min, rect.max - rect.min, fill, outline);
            }
        }
    }

    //------------[Draw world-space colliders, zones, crates, and player probes]-------------------
    fn render_debug_world_overlays(
        &self,
        renderer: &mut WgpuRenderer,
        interp_camera: Vec2,
        alpha: f32,
    ) {
        let view_box = AABB::from_pos_size(
            interp_camera - Vec2::splat(64.0),
            self.viewport_size + Vec2::splat(128.0),
        );

        Self::draw_debug_aabbs(
            renderer,
            &view_box,
            &self.map.solid_colliders,
            [0.10, 0.40, 0.85, 0.18],
            [0.20, 0.60, 1.00, 0.65],
        );
        Self::draw_debug_aabbs(
            renderer,
            &view_box,
            &self.map.one_way_platforms,
            [0.90, 0.70, 0.05, 0.22],
            [1.00, 0.85, 0.10, 0.85],
        );
        Self::draw_debug_aabbs(
            renderer,
            &view_box,
            &self.map.ice_colliders,
            [0.15, 0.80, 1.00, 0.25],
            [0.35, 0.95, 1.00, 0.95],
        );
        Self::draw_debug_aabbs(
            renderer,
            &view_box,
            &self.map.void_colliders,
            [0.95, 0.05, 0.05, 0.35],
            [1.00, 0.15, 0.15, 0.95],
        );
        Self::draw_debug_aabbs(
            renderer,
            &view_box,
            &self.map.spike_colliders,
            [0.95, 0.40, 0.05, 0.30],
            [1.00, 0.55, 0.10, 0.90],
        );

        // Note interaction zones (violet)
        for note in &self.map.notes {
            let n_box = AABB::from_pos_size(note.pos, note.size);
            if view_box.overlaps(&n_box) {
                renderer.draw_debug_box(
                    note.pos,
                    note.size,
                    [0.75, 0.40, 0.95, 0.18],
                    [0.88, 0.58, 1.00, 0.85],
                );
            }
        }

        // Pushable crates (orange-yellow)
        for krate in &self.crates {
            if krate.active {
                let interp_pos = krate.prev_pos.lerp(krate.pos, alpha);
                let c_box = AABB::from_pos_size(interp_pos, krate.size);
                if view_box.overlaps(&c_box) {
                    renderer.draw_debug_box(
                        c_box.min,
                        c_box.max - c_box.min,
                        [0.95, 0.65, 0.10, 0.25],
                        [1.00, 0.75, 0.15, 0.95],
                    );
                }
            }
        }

        // Interpolated player physics box (green) and hazard hurtbox (orange)
        let interp_player_pos = self.player.prev_pos.lerp(self.player.pos, alpha);
        renderer.draw_debug_box(
            interp_player_pos,
            self.player.size,
            [0.10, 0.90, 0.20, 0.28],
            [0.20, 1.00, 0.30, 0.95],
        );

        let inset = Vec2::splat(2.0);
        renderer.draw_debug_box(
            interp_player_pos + inset,
            self.player.size - inset * 2.0,
            [0.95, 0.35, 0.05, 0.20],
            [1.00, 0.45, 0.10, 0.90],
        );

        // Wall contact probes
        let left_probe = Vec2::new(interp_player_pos.x - 2.0, interp_player_pos.y + 4.0);
        let right_probe = Vec2::new(
            interp_player_pos.x + self.player.size.x,
            interp_player_pos.y + 4.0,
        );
        let probe_size = Vec2::new(2.0, self.player.size.y - 8.0);
        let l_col = if self.player.walled_left {
            [1.0, 0.85, 0.0, 0.95]
        } else {
            [0.3, 0.3, 0.3, 0.4]
        };
        let r_col = if self.player.walled_right {
            [1.0, 0.85, 0.0, 0.95]
        } else {
            [0.3, 0.3, 0.3, 0.4]
        };
        renderer.draw_quad(left_probe, probe_size, l_col);
        renderer.draw_quad(right_probe, probe_size, r_col);
    }

    //------------[Draw compact top-left F3 telemetry panel in 640x360 UI space]-------------------
    fn render_debug_hud_panel(&self, renderer: &mut WgpuRenderer) {
        let speed = self.player.vel.length();
        let dash_status = if self.player.can_dash { "READY" } else { "BUSY" };
        let step_label = if self.step_hz > 0.0 {
            format!("{:.0} Hz", self.step_hz)
        } else {
            "Dynamic".to_string()
        };
        let last_wall_str = match self.player.last_wall_dir {
            Some(-1) => "L",
            Some(1) => "R",
            _ => "-",
        };
        let form_str = match self.player.form {
            PlayerForm::Witch => "WITCH",
            PlayerForm::Beast => "BEAST",
        };
        let iframes_str = if self.player.invuln_timer > 0.0 {
            format!("{:.1}s", self.player.invuln_timer)
        } else {
            "-".to_string()
        };
        let ice_str = if self.player.on_ice { "Y" } else { "N" };
        let active_crates = self.crates.iter().filter(|c| c.active).count();

        let hud_lines = format!(
            "[F3 DEBUG]\nFPS:{} ({:.1}ms) | STEP:{}\nBACKEND:{} | {}\nFORM:{} | IFRAME:{}\nBOX:{}/{}\nPOS:{:.1},{:.1}\nVEL:{:.1},{:.1} (SPD:{:.1})\nSTATE:{:?} | GRND:{} ICE:{} | FACE:{:.0}\nWALL:L:{} R:{} ({}) | SL:{:.2}s\nDASH:{} | CD:{:.2}s\nMODE:{} [F4]",
            self.fps,
            self.frame_time_ms,
            step_label,
            self.active_backend_name,
            self.timestep_mode_name,
            form_str,
            iframes_str,
            active_crates,
            self.crates.len(),
            self.player.pos.x,
            self.player.pos.y,
            self.player.vel.x,
            self.player.vel.y,
            speed,
            self.player.state,
            self.player.grounded,
            ice_str,
            self.player.facing,
            self.player.walled_left,
            self.player.walled_right,
            last_wall_str,
            self.player.wall_slide_timer,
            dash_status,
            self.player.dash_cooldown,
            self.current_window_mode,
        );

        let text_scale = 0.60;
        let pad = Vec2::splat(4.5);
        let text_size = WgpuRenderer::measure_debug_text(&hud_lines, text_scale);
        let panel_pos = Vec2::new(6.0, 6.0);
        let panel_size = text_size + pad * 2.0;

        renderer.draw_debug_box(
            panel_pos,
            panel_size,
            [0.02, 0.03, 0.05, 0.85],
            [0.20, 0.55, 0.90, 0.80],
        );
        renderer.draw_debug_text(
            &hud_lines,
            panel_pos + pad,
            [0.90, 0.95, 1.00, 1.0],
            text_scale,
        );
    }
}
