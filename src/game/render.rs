//! World rendering, diagnostic collider overlays, and compact F3 telemetry HUD.

use glam::Vec2;
use crate::engine::{PointLight, UI_VIEWPORT_SIZE, WgpuRenderer};
use crate::map::{InteractiveKind, calc_tile_uv};
use crate::physics::{AABB, BOX_SIZE};
use crate::player::PlayerForm;
use super::Game;

// Pale-yellow moonlight color emitted by uncollected Moon collectibles
pub(crate) const MOON_LIGHT_COLOR: [f32; 3] = [1.0, 0.96, 0.62];
// Background tile scale in world pixels (matches existing 64 px visual brick scale)
pub(crate) const BG_TILE_SIZE: f32 = 64.0;
// Background parallax ratio relative to camera movement (0.0 = static, 1.0 = world-locked)
pub(crate) const BG_PARALLAX_FACTOR: f32 = 0.30;

//------------[Compute repeating background UV window with fractional camera parallax]-------------------
pub(crate) fn compute_bg_uv(
    camera_pos: Vec2,
    viewport_size: Vec2,
    tile_size: f32,
    parallax: f32,
) -> (Vec2, Vec2) {
    let safe_tile = tile_size.max(1.0);
    let raw_min = (camera_pos * parallax) / safe_tile;
    // Wrap UV origin into [0, 1) to prevent float precision drift across large maps
    let uv_min = Vec2::new(raw_min.x.rem_euclid(1.0), raw_min.y.rem_euclid(1.0));
    let uv_max = uv_min + viewport_size / safe_tile;
    (uv_min, uv_max)
}

impl Game {
    //------------[Render full game frame across World, Overlay, and Ui phases]-------------------
    pub fn render(&self, renderer: &mut WgpuRenderer, alpha: f32) {
        self.render_world(renderer, alpha);
        // Route F3 world boxes, open notes, cat speech, and Saved popups through Overlay for 100% brightness + PSX/CRT
        if self.debug_mode
            || self.is_note_open()
            || self.has_active_cat_speech()
            || self.has_active_saved_popup()
        {
            renderer.begin_overlay_phase();
            self.render_overlay(renderer, alpha);
        }
        // Keep raw [F3 DEBUG] HUD panel in Ui phase so corner text stays sharp without CRT warp
        if self.debug_mode {
            renderer.begin_ui_phase();
            self.render_ui(renderer);
        }
    }

    //------------[Collect active world lights with player aura prioritized first]-------------------
    fn collect_world_lights(&self, alpha: f32) -> Vec<PointLight> {
        let mut lights = Vec::with_capacity(self.map.lights.len() + 4);

        // 1. Player aura always sits at index 0 so dense maps never cull the player light
        let interp_player_pos = self.player.prev_pos.lerp(self.player.pos, alpha);
        let player_color = match self.player.form {
            PlayerForm::Witch => [0.92, 0.94, 1.0],
            PlayerForm::Beast => [1.0, 0.46, 0.42],
        };
        lights.push(PointLight {
            pos: interp_player_pos + self.player.size * 0.5,
            radius: 84.0,
            intensity: 1.0,
            color: player_color,
        });

        // 2. Uncollected Moon collectibles emit a bright pale-yellow glow until picked up
        for item in &self.map.interactives {
            if item.kind == InteractiveKind::Moon && !item.activated {
                lights.push(PointLight {
                    pos: item.pos + item.size * 0.5,
                    radius: 76.0,
                    intensity: 1.15,
                    color: MOON_LIGHT_COLOR,
                });
            }
        }

        // 3. Static map lamps from ts_main tile 6 and TMX <objectgroup> light objects
        lights.extend_from_slice(&self.map.lights);
        lights
    }

    //------------[Render world layer subject to 2D lighting and PSX/CRT post-processing]-------------------
    pub fn render_world(&self, renderer: &mut WgpuRenderer, alpha: f32) {
        let interp_camera = self.prev_camera_pos.lerp(self.camera_pos, alpha);
        renderer.set_camera(interp_camera, self.viewport_size);

        // Upload active world point lights for the post-processing pass
        let lights = self.collect_world_lights(alpha);
        renderer.set_world_lights(true, interp_camera, self.viewport_size, &lights);

        // Background tiled seamlessly across the 512x288 viewport with smooth camera parallax
        if let Some(bg_texture) = &self.bg_texture {
            let (uv_min, uv_max) = compute_bg_uv(
                interp_camera,
                self.viewport_size,
                BG_TILE_SIZE,
                BG_PARALLAX_FACTOR,
            );
            renderer.draw_texture_rect(
                interp_camera,
                self.viewport_size,
                uv_min,
                uv_max,
                bg_texture.id,
                &bg_texture.bind_group,
                [0.85, 0.85, 0.95, 1.0],
            );
        }

        // Map geometry (technical ts_main tiles hidden unless F3 debug is enabled)
        self.map
            .render(renderer, interp_camera, self.viewport_size, self.debug_mode);

        // Dynamic Moon collectibles (local_id == 1) and pushable crates (local_id == 10) from ts_main
        let functional_ts = self.map.functional_tileset();
        let main_tex = functional_ts.and_then(|ts| ts.texture.as_ref());

        if let (Some(ts), Some(tex)) = (functional_ts, main_tex) {
            let (moon_u0, moon_u1, moon_v0, moon_v1) = calc_tile_uv(1, ts.cols, ts.rows);
            let view_box = AABB::from_pos_size(
                interp_camera - Vec2::splat(self.map.tile_size * 2.0),
                self.viewport_size + Vec2::splat(self.map.tile_size * 4.0),
            );
            for item in &self.map.interactives {
                if item.kind == InteractiveKind::Moon
                    && !item.activated
                    && view_box.overlaps(&AABB::from_pos_size(item.pos, item.size))
                {
                    renderer.draw_texture_rect(
                        item.pos,
                        item.size,
                        Vec2::new(moon_u0, moon_v0),
                        Vec2::new(moon_u1, moon_v1),
                        tex.id,
                        &tex.bind_group,
                        [1.0, 1.0, 1.0, 1.0],
                    );
                }
            }
        }

        // Pushable crates rendered from ts_main local_id == 10 with safe quad fallback
        let crate_size = Vec2::splat(BOX_SIZE);
        for krate in &self.crates {
            if krate.active {
                let interp_pos = krate.prev_pos.lerp(krate.pos, alpha);
                if let (Some(ts), Some(tex)) = (functional_ts, main_tex) {
                    let (u0, u1, v0, v1) = calc_tile_uv(10, ts.cols, ts.rows);
                    renderer.draw_texture_rect(
                        interp_pos,
                        crate_size,
                        Vec2::new(u0, v0),
                        Vec2::new(u1, v1),
                        tex.id,
                        &tex.bind_group,
                        [1.0, 1.0, 1.0, 1.0],
                    );
                } else {
                    renderer.draw_quad(interp_pos, crate_size, [0.55, 0.35, 0.18, 1.0]);
                    renderer.draw_rect_outline(
                        interp_pos,
                        crate_size,
                        1.5,
                        [0.28, 0.16, 0.07, 1.0],
                    );
                }
            }
        }

        // Animated CatNpc sprites rendered in World phase so 2D lighting and PSX/CRT apply naturally
        if let Some(sheet) = &self.cat_sprite {
            let total_cols = sheet.frame_count.max(1) as f32;
            for cat in &self.cats {
                let col = (cat.anim_frame % sheet.frame_count.max(1)) as f32;
                let u0 = col / total_cols;
                let u1 = (col + 1.0) / total_cols;
                renderer.draw_texture_rect(
                    cat.pos,
                    cat.size,
                    Vec2::new(u0, 0.0),
                    Vec2::new(u1, 1.0),
                    sheet.texture.id,
                    &sheet.texture.bind_group,
                    [1.0, 1.0, 1.0, 1.0],
                );
            }
        }

        self.player.render(renderer, alpha);

        // Blackout restart / door transition fade rendered in world phase so PSX/CRT applies
        if self.fade_alpha > 0.005 {
            renderer.draw_quad(
                interp_camera,
                self.viewport_size,
                [0.0, 0.0, 0.0, self.fade_alpha],
            );
        }

        // Draw [W] prompts over nearby notes, doors, checkpoints, and silent cats while no note is open
        if self.active_note.is_none() && self.pending_door_fade.is_none() {
            if let Some(note) = self.nearby_note.and_then(|idx| self.map.notes.get(idx)) {
                Self::draw_interact_badge(renderer, note.pos, note.size);
            }
            if let Some(door) = self.nearby_door.and_then(|idx| self.map.doors.get(idx)) {
                Self::draw_interact_badge(renderer, door.pos, door.size);
            }
            if let Some(item) = self
                .nearby_checkpoint
                .and_then(|idx| self.map.interactives.get(idx))
                && !self.has_saved_popup_at(item.pos)
            {
                Self::draw_interact_badge(renderer, item.pos, item.size);
            }
            if let Some(cat) = self.nearby_cat.and_then(|idx| self.cats.get(idx))
                && cat.speech_text.is_none()
            {
                Self::draw_interact_badge(renderer, cat.pos, cat.size);
            }
        }
    }

    //------------[Render full-brightness F3 world overlays, popups, cat speech, and note panel for PSX/CRT pass]-------------------
    pub fn render_overlay(&self, renderer: &mut WgpuRenderer, alpha: f32) {
        if !self.debug_mode
            && !self.is_note_open()
            && !self.has_active_cat_speech()
            && !self.has_active_saved_popup()
        {
            return;
        }
        if self.debug_mode {
            self.render_debug_world_overlays(renderer, alpha);
        }
        if self.has_active_saved_popup() {
            self.render_saved_popups(renderer, alpha);
        }
        if self.has_active_cat_speech() {
            self.render_cat_speech_overlays(renderer, alpha);
        }
        if let Some(note) = self.active_note.and_then(|idx| self.map.notes.get(idx)) {
            self.render_note_overlay(renderer, note);
        }
    }

    //------------[Render sharp F3 diagnostic HUD directly on swapchain]-------------------
    pub fn render_ui(&self, renderer: &mut WgpuRenderer) {
        if !self.debug_mode {
            return;
        }
        self.render_debug_hud(renderer);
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

    //------------[Draw world-space colliders, zones, light markers, crates, and player probes]-------------------
    fn render_debug_world_overlays(&self, renderer: &mut WgpuRenderer, alpha: f32) {
        let interp_camera = self.prev_camera_pos.lerp(self.camera_pos, alpha);
        renderer.set_camera(interp_camera, self.viewport_size);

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

        // Door transition zones (bright cyan)
        for door in &self.map.doors {
            let d_box = AABB::from_pos_size(door.pos, door.size);
            if view_box.overlaps(&d_box) {
                renderer.draw_debug_box(
                    door.pos,
                    door.size,
                    [0.10, 0.88, 0.95, 0.22],
                    [0.25, 0.98, 1.00, 0.95],
                );
            }
        }

        // Map light markers (subtle yellow 6x6 center marker and soft radius hint box)
        for light in &self.map.lights {
            let marker_size = Vec2::splat(6.0);
            let marker_pos = light.pos - marker_size * 0.5;
            let marker_box = AABB::from_pos_size(marker_pos, marker_size);
            if view_box.overlaps(&marker_box) {
                renderer.draw_debug_box(
                    marker_pos,
                    marker_size,
                    [1.00, 0.92, 0.25, 0.55],
                    [1.00, 0.95, 0.45, 0.95],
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
    fn render_debug_hud(&self, renderer: &mut WgpuRenderer) {
        renderer.set_camera(Vec2::ZERO, UI_VIEWPORT_SIZE);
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
