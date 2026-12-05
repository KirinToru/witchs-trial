//! Visual rendering for keyboard-driven menu screens, settings, pause overlay, and stats.

use glam::Vec2;
use crate::engine::WgpuRenderer;
use super::{LevelStats, MenuScreen, MenuSystem, SettingItem};

// Shared styling for highlighted selectable menu buttons and rows
struct HighlightStyle {
    box_fill: [f32; 4],
    box_outline: [f32; 4],
    selected_text: [f32; 4],
    normal_text: [f32; 4],
}

const RED_BUTTON_STYLE: HighlightStyle = HighlightStyle {
    box_fill: [0.25, 0.04, 0.04, 0.55],
    box_outline: [0.95, 0.20, 0.20, 0.90],
    selected_text: [1.0, 0.95, 0.95, 1.0],
    normal_text: [0.70, 0.70, 0.78, 0.85],
};

const PAUSE_BUTTON_STYLE: HighlightStyle = HighlightStyle {
    box_fill: [0.25, 0.04, 0.04, 0.65],
    ..RED_BUTTON_STYLE
};

const GOLD_BUTTON_STYLE: HighlightStyle = HighlightStyle {
    box_fill: [0.25, 0.18, 0.04, 0.65],
    box_outline: [1.00, 0.85, 0.20, 0.90],
    selected_text: [1.0, 0.95, 0.85, 1.0],
    normal_text: [0.72, 0.72, 0.80, 0.85],
};

//------------[Draw horizontally centered title with optional 2 px drop shadow]-------------------
fn draw_centered_title(
    renderer: &mut WgpuRenderer,
    viewport_width: f32,
    text: &str,
    y: f32,
    scale: f32,
    color: [f32; 4],
    shadow: Option<[f32; 4]>,
) {
    let text_w = text.len() as f32 * 8.0 * scale;
    let x = (viewport_width - text_w) * 0.5;
    if let Some(shadow_color) = shadow {
        renderer.draw_debug_text(text, Vec2::new(x + 2.0, y + 2.0), shadow_color, scale);
    }
    renderer.draw_debug_text(text, Vec2::new(x, y), color, scale);
}

//------------[Draw horizontally centered footer hint line]-------------------
fn draw_centered_footer(
    renderer: &mut WgpuRenderer,
    viewport_size: Vec2,
    text: &str,
    bottom_offset: f32,
    color: [f32; 4],
) {
    let scale = 0.8;
    let text_w = text.len() as f32 * 8.0 * scale;
    let x = (viewport_size.x - text_w) * 0.5;
    renderer.draw_debug_text(text, Vec2::new(x, viewport_size.y - bottom_offset), color, scale);
}

// Vertical geometry parameters for centered menu button lists
#[derive(Clone, Copy)]
struct OptionListLayout {
    start_y: f32,
    spacing: f32,
    scale: f32,
}

// Geometry parameters shared by rows inside a panel container
#[derive(Clone, Copy)]
struct PanelRowLayout {
    panel_x: f32,
    panel_w: f32,
    pad_y: f32,
    scale: f32,
}

//------------[Draw centered vertical button list with highlight box]-------------------
fn draw_centered_options(
    renderer: &mut WgpuRenderer,
    viewport_width: f32,
    options: &[&str],
    selected: usize,
    layout: OptionListLayout,
    style: &HighlightStyle,
) {
    for (idx, &opt) in options.iter().enumerate() {
        let y = layout.start_y + idx as f32 * layout.spacing;
        let is_selected = selected == idx;
        let label = if is_selected {
            format!("> {} <", opt)
        } else {
            format!("  {}  ", opt)
        };
        let w = label.len() as f32 * 8.0 * layout.scale;
        let x = (viewport_width - w) * 0.5;

        if is_selected {
            let pad_x = 12.0;
            let pad_y = 4.0;
            renderer.draw_debug_box(
                Vec2::new(x - pad_x, y - pad_y),
                Vec2::new(w + pad_x * 2.0, 8.0 * layout.scale + pad_y * 2.0),
                style.box_fill,
                style.box_outline,
            );
            renderer.draw_debug_text(&label, Vec2::new(x, y), style.selected_text, layout.scale);
        } else {
            renderer.draw_debug_text(&label, Vec2::new(x, y), style.normal_text, layout.scale);
        }
    }
}

//------------[Draw one left-aligned selectable row inside a container panel]-------------------
fn draw_panel_row(
    renderer: &mut WgpuRenderer,
    layout: PanelRowLayout,
    y: f32,
    label: &str,
    is_selected: bool,
    normal_color: [f32; 4],
) {
    let prefix = if is_selected { "> " } else { "  " };
    let full_line = format!("{}{}", prefix, label);

    if is_selected {
        renderer.draw_debug_box(
            Vec2::new(layout.panel_x + 8.0, y - layout.pad_y),
            Vec2::new(
                layout.panel_w - 16.0,
                8.0 * layout.scale + layout.pad_y * 2.0,
            ),
            [0.22, 0.05, 0.05, 0.60],
            [0.90, 0.22, 0.22, 0.85],
        );
        renderer.draw_debug_text(
            &full_line,
            Vec2::new(layout.panel_x + 16.0, y),
            [1.0, 0.95, 0.90, 1.0],
            layout.scale,
        );
    } else {
        renderer.draw_debug_text(
            &full_line,
            Vec2::new(layout.panel_x + 16.0, y),
            normal_color,
            layout.scale,
        );
    }
}

impl MenuSystem {
    //------------[Render active menu screen in 640x360 UI space]-------------------
    pub fn render(&self, renderer: &mut WgpuRenderer, viewport_size: Vec2) {
        // Darken background: translucent over paused world, solid black for standalone screens
        let bg_alpha = match self.screen {
            MenuScreen::Pause => 0.65,
            MenuScreen::Settings if self.settings_return_screen == MenuScreen::Pause => 0.75,
            _ => 1.0,
        };
        renderer.draw_quad(Vec2::ZERO, viewport_size, [0.0, 0.0, 0.0, bg_alpha]);

        match self.screen {
            MenuScreen::Main => self.render_main_screen(renderer, viewport_size),
            MenuScreen::MapSelect => self.render_map_select_screen(renderer, viewport_size),
            MenuScreen::Settings => self.render_settings_screen(renderer, viewport_size),
            MenuScreen::LevelComplete => self.render_level_complete_screen(renderer, viewport_size),
            MenuScreen::Pause => self.render_pause_screen(renderer, viewport_size),
        }
    }

    //------------[Render main title screen]-------------------
    fn render_main_screen(&self, renderer: &mut WgpuRenderer, viewport_size: Vec2) {
        draw_centered_title(
            renderer,
            viewport_size.x,
            "Witch's Trial",
            65.0,
            2.4,
            [0.98, 0.12, 0.12, 1.0],
            Some([0.25, 0.02, 0.02, 0.9]),
        );
        draw_centered_options(
            renderer,
            viewport_size.x,
            &["START GAME", "SETTINGS", "EXIT"],
            self.main_selected,
            OptionListLayout {
                start_y: 150.0,
                spacing: 36.0,
                scale: 1.25,
            },
            &RED_BUTTON_STYLE,
        );
        draw_centered_footer(
            renderer,
            viewport_size,
            "[W / S] Navigate  |  [ENTER / SPACE] Select",
            30.0,
            [0.45, 0.45, 0.55, 0.70],
        );
    }

    //------------[Render map selection screen]-------------------
    fn render_map_select_screen(&self, renderer: &mut WgpuRenderer, viewport_size: Vec2) {
        draw_centered_title(
            renderer,
            viewport_size.x,
            "SELECT MAP",
            35.0,
            1.8,
            [0.98, 0.16, 0.16, 1.0],
            Some([0.25, 0.02, 0.02, 0.9]),
        );

        let panel_w = 460.0;
        let total_items = self.available_maps.len() + 1;
        let row_spacing = 30.0;
        let panel_h = (total_items as f32 * row_spacing + 36.0).clamp(160.0, 260.0);
        let panel_x = (viewport_size.x - panel_w) * 0.5;
        let panel_y = 75.0;

        renderer.draw_debug_box(
            Vec2::new(panel_x, panel_y),
            Vec2::new(panel_w, panel_h),
            [0.05, 0.06, 0.09, 0.88],
            [0.30, 0.45, 0.65, 0.75],
        );

        let opt_scale = 0.95;
        let row_start_y = panel_y + 18.0;
        let row_layout = PanelRowLayout {
            panel_x,
            panel_w,
            pad_y: 4.0,
            scale: opt_scale,
        };

        if self.available_maps.is_empty() {
            let empty_msg = "< No maps found in assets/maps >";
            let w = empty_msg.len() as f32 * 8.0 * opt_scale;
            renderer.draw_debug_text(
                empty_msg,
                Vec2::new((viewport_size.x - w) * 0.5, row_start_y),
                [0.85, 0.45, 0.45, 0.9],
                opt_scale,
            );
        } else {
            for (idx, map_name) in self.available_maps.iter().enumerate() {
                let y = row_start_y + idx as f32 * row_spacing;
                let clean_name = map_name.strip_suffix(".tmx").unwrap_or(map_name.as_str());
                draw_panel_row(
                    renderer,
                    row_layout,
                    y,
                    clean_name,
                    self.map_selected == idx,
                    [0.72, 0.72, 0.80, 0.85],
                );
            }
        }

        let back_idx = self.available_maps.len();
        let back_y = row_start_y + back_idx as f32 * row_spacing;
        draw_panel_row(
            renderer,
            row_layout,
            back_y,
            "< Back to Main Menu >",
            self.map_selected == back_idx,
            [0.65, 0.65, 0.72, 0.80],
        );

        draw_centered_footer(
            renderer,
            viewport_size,
            "[W / S] Select  |  [ENTER] Launch  |  [ESC] Back",
            25.0,
            [0.45, 0.45, 0.55, 0.70],
        );
    }

    //------------[Format display line for one visible settings row]-------------------
    fn format_setting_row(&self, item: SettingItem) -> String {
        let on_off = |v: bool| if v { "Enabled" } else { "Disabled" };
        match item {
            SettingItem::WindowMode => {
                format!("Window Mode:        < {} >", self.settings.window_mode.label())
            }
            SettingItem::VSync => format!("Vsync:              < {} >", on_off(self.settings.vsync)),
            SettingItem::MatchTimestep => {
                format!("Match Timestep:     < {} >", on_off(self.settings.match_timestep))
            }
            SettingItem::FpsLock => {
                format!("Lock FPS:           < {} >", self.settings.fps_lock.label())
            }
            SettingItem::TimestepMode => {
                format!("Timestep Mode:      < {} >", self.settings.timestep_mode.label())
            }
            SettingItem::AutoBhop => {
                format!("Auto Bunny Hop:     < {} >", on_off(self.settings.auto_bhop))
            }
            SettingItem::PsxShader => {
                format!("PSX Shader:         < {} >", on_off(self.settings.psx_shader))
            }
            SettingItem::MusicVolume => {
                format!("Music Volume:       < {}% >", self.settings.music_volume)
            }
            SettingItem::SfxVolume => {
                format!("SFX Volume:         < {}% >", self.settings.sfx_volume)
            }
            SettingItem::GraphicsBackend => format!(
                "Graphics Backend:   < {} >",
                self.settings.graphics_backend.label()
            ),
            SettingItem::Back => match self.settings_return_screen {
                MenuScreen::Pause => "            < Back to Pause Menu >".to_string(),
                _ => "            < Back to Main Menu >".to_string(),
            },
        }
    }

    //------------[Render settings configuration screen]-------------------
    fn render_settings_screen(&self, renderer: &mut WgpuRenderer, viewport_size: Vec2) {
        draw_centered_title(
            renderer,
            viewport_size.x,
            "SETTINGS",
            14.0,
            1.6,
            [0.95, 0.18, 0.18, 1.0],
            None,
        );

        let panel_w = 460.0;
        let panel_h = 276.0;
        let panel_x = (viewport_size.x - panel_w) * 0.5;
        let panel_y = 35.0;

        renderer.draw_debug_box(
            Vec2::new(panel_x, panel_y),
            Vec2::new(panel_w, panel_h),
            [0.05, 0.06, 0.09, 0.88],
            [0.30, 0.45, 0.65, 0.75],
        );

        let visible = self.visible_settings();
        let row_start_y = panel_y + 9.0;
        let row_spacing = 22.0;
        let row_layout = PanelRowLayout {
            panel_x,
            panel_w,
            pad_y: 3.0,
            scale: 0.85,
        };

        for (idx, &item) in visible.iter().enumerate() {
            let y = row_start_y + idx as f32 * row_spacing;
            let text = self.format_setting_row(item);
            draw_panel_row(
                renderer,
                row_layout,
                y,
                &text,
                self.settings_selected == idx,
                [0.72, 0.72, 0.80, 0.85],
            );
        }

        // Yellow restart notice shown only when a restart-requiring backend setting changed
        if self.settings.graphics_backend != self.initial_backend {
            let notice = "* Some settings will take effect after game restart.";
            let notice_scale = 0.75;
            let notice_w = notice.len() as f32 * 8.0 * notice_scale;
            renderer.draw_debug_text(
                notice,
                Vec2::new((viewport_size.x - notice_w) * 0.5, panel_y + panel_h - 19.0),
                [0.95, 0.85, 0.20, 0.95],
                notice_scale,
            );
        }

        draw_centered_footer(
            renderer,
            viewport_size,
            "[W / S] Select  |  [A / D / ENTER] Adjust  |  [ESC] Back",
            24.0,
            [0.45, 0.45, 0.55, 0.70],
        );
    }

    //------------[Render level complete summary screen]-------------------
    fn render_level_complete_screen(&self, renderer: &mut WgpuRenderer, viewport_size: Vec2) {
        draw_centered_title(
            renderer,
            viewport_size.x,
            "LEVEL COMPLETE!",
            25.0,
            2.0,
            [1.00, 0.85, 0.15, 1.0],
            Some([0.25, 0.18, 0.02, 0.9]),
        );

        let panel_w = 380.0;
        let panel_h = 110.0;
        let panel_x = (viewport_size.x - panel_w) * 0.5;
        let panel_y = 65.0;

        renderer.draw_debug_box(
            Vec2::new(panel_x, panel_y),
            Vec2::new(panel_w, panel_h),
            [0.05, 0.06, 0.09, 0.92],
            [0.85, 0.70, 0.15, 0.80],
        );

        let stats = self.level_stats.unwrap_or(LevelStats {
            time_secs: 0.0,
            deaths: 0,
            jumps: 0,
            dashes: 0,
        });
        let minutes = (stats.time_secs / 60.0).floor() as u32;
        let seconds = (stats.time_secs % 60.0).floor() as u32;
        let millis = ((stats.time_secs - stats.time_secs.floor()) * 100.0).floor() as u32;
        let time_str = format!("{:02}:{:02}.{:02}", minutes, seconds, millis);

        let stats_lines = [
            format!("CLEAR TIME:    {}", time_str),
            format!("TOTAL DEATHS:  {}", stats.deaths),
            format!("TOTAL JUMPS:   {}", stats.jumps),
            format!("TOTAL DASHES:  {}", stats.dashes),
        ];
        for (idx, line) in stats_lines.iter().enumerate() {
            renderer.draw_debug_text(
                line,
                Vec2::new(panel_x + 24.0, panel_y + 12.0 + idx as f32 * 22.0),
                [0.92, 0.95, 1.0, 1.0],
                0.95,
            );
        }

        draw_centered_options(
            renderer,
            viewport_size.x,
            &["RESTART LEVEL", "SELECT MAP", "MAIN MENU"],
            self.complete_selected,
            OptionListLayout {
                start_y: 195.0,
                spacing: 34.0,
                scale: 1.10,
            },
            &GOLD_BUTTON_STYLE,
        );
        draw_centered_footer(
            renderer,
            viewport_size,
            "[W / S] Navigate  |  [ENTER / SPACE] Select Option",
            25.0,
            [0.45, 0.45, 0.55, 0.70],
        );
    }

    //------------[Render pause menu overlay]-------------------
    fn render_pause_screen(&self, renderer: &mut WgpuRenderer, viewport_size: Vec2) {
        draw_centered_title(
            renderer,
            viewport_size.x,
            "PAUSED",
            65.0,
            2.2,
            [0.98, 0.16, 0.16, 1.0],
            Some([0.25, 0.02, 0.02, 0.9]),
        );
        draw_centered_options(
            renderer,
            viewport_size.x,
            &["CONTINUE", "SETTINGS", "MAIN MENU"],
            self.pause_selected,
            OptionListLayout {
                start_y: 150.0,
                spacing: 36.0,
                scale: 1.25,
            },
            &PAUSE_BUTTON_STYLE,
        );
        draw_centered_footer(
            renderer,
            viewport_size,
            "[W / S] Select  |  [ENTER / SPACE] Confirm  |  [ESC] Resume",
            30.0,
            [0.65, 0.65, 0.75, 0.85],
        );
    }
}
