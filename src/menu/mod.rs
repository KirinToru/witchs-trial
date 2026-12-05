//! Keyboard-driven menu screens, configuration settings, and pause overlay.

pub mod render;
pub mod types;

pub use types::{
    GameSettings, LevelStats, MenuScreen, SettingItem, TimestepMode, WindowDisplayMode,
};
// Re-exported for unit test suite (menu::tests::test_fps_lock_cycling)
#[cfg(test)]
pub use types::FpsLockOption;

use glam::Vec2;
use crate::engine::{GraphicsBackendOption, InputState, Key, SfxEvent};

pub struct MenuSystem {
    pub screen: MenuScreen,
    pub main_selected: usize,
    pub map_selected: usize,
    pub available_maps: Vec<String>,
    pub selected_map_path: Option<String>,
    pub settings_selected: usize,
    pub complete_selected: usize,
    pub pause_selected: usize,
    pub settings_return_screen: MenuScreen,
    pub settings: GameSettings,
    pub initial_backend: GraphicsBackendOption,
    pub request_start_game: bool,
    pub request_restart_level: bool,
    pub request_resume_game: bool,
    pub request_exit: bool,
    pub settings_changed: bool,
    pub level_stats: Option<LevelStats>,
    pub pending_sfx: Vec<SfxEvent>,
}

//------------[Step wrapped vertical cursor index and emit menu move sound]-------------------
fn step_cursor(
    selected: &mut usize,
    total_items: usize,
    input: &InputState,
    pending_sfx: &mut Vec<SfxEvent>,
) {
    if total_items == 0 {
        return;
    }
    if input.is_just_pressed(Key::Up) {
        *selected = if *selected == 0 {
            total_items - 1
        } else {
            *selected - 1
        };
        pending_sfx.push(SfxEvent::MenuMove);
    }
    if input.is_just_pressed(Key::Down) {
        *selected = (*selected + 1) % total_items;
        pending_sfx.push(SfxEvent::MenuMove);
    }
}

impl MenuSystem {
    //------------[Scan available map files from disk and embedded bundle]-------------------
    pub fn refresh_maps(&mut self) {
        self.available_maps = crate::engine::assets::list_maps();
        let total_items = self.available_maps.len() + 1;
        if self.map_selected >= total_items {
            self.map_selected = 0;
        }
    }

    //------------[Create menu system with persisted settings]-------------------
    pub fn new() -> Self {
        let loaded_settings = GameSettings::load_or_default();
        let initial_backend = loaded_settings.graphics_backend;
        let mut menu = Self {
            screen: MenuScreen::Main,
            main_selected: 0,
            map_selected: 0,
            available_maps: Vec::new(),
            selected_map_path: None,
            settings_selected: 0,
            complete_selected: 0,
            pause_selected: 0,
            settings_return_screen: MenuScreen::Main,
            settings: loaded_settings,
            initial_backend,
            request_start_game: false,
            request_restart_level: false,
            request_resume_game: false,
            request_exit: false,
            settings_changed: false,
            level_stats: None,
            pending_sfx: Vec::new(),
        };
        menu.refresh_maps();
        menu
    }

    //------------[Build ordered list of currently visible settings rows]-------------------
    pub fn visible_settings(&self) -> Vec<SettingItem> {
        let mut items = vec![SettingItem::WindowMode, SettingItem::VSync];

        if !self.settings.vsync {
            items.push(SettingItem::MatchTimestep);
            if !self.settings.match_timestep {
                items.push(SettingItem::FpsLock);
            }
        }

        items.extend_from_slice(&[
            SettingItem::TimestepMode,
            SettingItem::AutoBhop,
            SettingItem::Shader,
            SettingItem::MusicVolume,
            SettingItem::SfxVolume,
            SettingItem::GraphicsBackend,
            SettingItem::Back,
        ]);
        items
    }

    //------------[Cycle setting forward or return from settings screen]-------------------
    fn activate_setting_next(&mut self, item: SettingItem, wrap_volume: bool) {
        match item {
            SettingItem::WindowMode => self.settings.window_mode = self.settings.window_mode.next(),
            SettingItem::VSync => self.settings.vsync = !self.settings.vsync,
            SettingItem::MatchTimestep => {
                self.settings.match_timestep = !self.settings.match_timestep;
            }
            SettingItem::FpsLock => self.settings.fps_lock = self.settings.fps_lock.next(),
            SettingItem::TimestepMode => {
                self.settings.timestep_mode = self.settings.timestep_mode.next();
            }
            SettingItem::AutoBhop => self.settings.auto_bhop = !self.settings.auto_bhop,
            SettingItem::Shader => {
                self.settings.shader_mode = self.settings.shader_mode.next();
            }
            SettingItem::MusicVolume => {
                // Clamp at 100% with Right arrow, wrap to 0% with Enter/Space
                if wrap_volume && self.settings.music_volume >= 100 {
                    self.settings.music_volume = 0;
                } else {
                    self.settings.music_volume = (self.settings.music_volume + 10).min(100);
                }
            }
            SettingItem::SfxVolume => {
                if wrap_volume && self.settings.sfx_volume >= 100 {
                    self.settings.sfx_volume = 0;
                } else {
                    self.settings.sfx_volume = (self.settings.sfx_volume + 10).min(100);
                }
            }
            SettingItem::GraphicsBackend => {
                self.settings.graphics_backend = self.settings.graphics_backend.next();
            }
            SettingItem::Back => {
                self.screen = self.settings_return_screen;
                return;
            }
        }
        self.settings_changed = true;
        self.settings.save();
    }

    //------------[Cycle setting backward or return from settings screen]-------------------
    fn activate_setting_prev(&mut self, item: SettingItem) {
        match item {
            SettingItem::WindowMode => self.settings.window_mode = self.settings.window_mode.prev(),
            SettingItem::VSync => self.settings.vsync = !self.settings.vsync,
            SettingItem::MatchTimestep => {
                self.settings.match_timestep = !self.settings.match_timestep;
            }
            SettingItem::FpsLock => self.settings.fps_lock = self.settings.fps_lock.prev(),
            SettingItem::TimestepMode => {
                self.settings.timestep_mode = self.settings.timestep_mode.prev();
            }
            SettingItem::AutoBhop => self.settings.auto_bhop = !self.settings.auto_bhop,
            SettingItem::Shader => {
                self.settings.shader_mode = self.settings.shader_mode.prev();
            }
            SettingItem::MusicVolume => {
                self.settings.music_volume = self.settings.music_volume.saturating_sub(10);
            }
            SettingItem::SfxVolume => {
                self.settings.sfx_volume = self.settings.sfx_volume.saturating_sub(10);
            }
            SettingItem::GraphicsBackend => {
                self.settings.graphics_backend = self.settings.graphics_backend.prev();
            }
            SettingItem::Back => {
                self.screen = self.settings_return_screen;
                return;
            }
        }
        self.settings_changed = true;
        self.settings.save();
    }

    //------------[Handle main menu keyboard navigation]-------------------
    fn update_main_screen(&mut self, input: &InputState) {
        step_cursor(&mut self.main_selected, 3, input, &mut self.pending_sfx);
        if input.is_just_pressed(Key::Confirm) {
            self.pending_sfx.push(SfxEvent::MenuConfirm);
            match self.main_selected {
                0 => {
                    self.refresh_maps();
                    self.screen = MenuScreen::MapSelect;
                    self.map_selected = 0;
                }
                1 => {
                    self.settings_return_screen = MenuScreen::Main;
                    self.screen = MenuScreen::Settings;
                    self.settings_selected = 0;
                }
                2 => self.request_exit = true,
                _ => {}
            }
        }
    }

    //------------[Handle map selection screen navigation]-------------------
    fn update_map_select_screen(&mut self, input: &InputState) {
        let total_items = self.available_maps.len() + 1;
        step_cursor(&mut self.map_selected, total_items, input, &mut self.pending_sfx);

        if input.is_just_pressed(Key::Confirm) {
            self.pending_sfx.push(SfxEvent::MenuConfirm);
            if let Some(chosen_file) = self.available_maps.get(self.map_selected) {
                self.selected_map_path = Some(format!("assets/maps/{}", chosen_file));
                self.request_start_game = true;
            } else {
                self.screen = MenuScreen::Main;
            }
        }
        if input.is_just_pressed(Key::Escape) {
            self.pending_sfx.push(SfxEvent::MenuMove);
            self.screen = MenuScreen::Main;
        }
    }

    //------------[Handle settings screen navigation and adjustments]-------------------
    fn update_settings_screen(&mut self, input: &InputState) {
        let visible = self.visible_settings();
        let total_settings = visible.len();
        if self.settings_selected >= total_settings {
            self.settings_selected = total_settings.saturating_sub(1);
        }

        step_cursor(
            &mut self.settings_selected,
            total_settings,
            input,
            &mut self.pending_sfx,
        );

        let selected_item = visible.get(self.settings_selected).copied();
        if input.is_just_pressed(Key::Left)
            && let Some(item) = selected_item
        {
            self.activate_setting_prev(item);
            self.pending_sfx.push(if item == SettingItem::Back {
                SfxEvent::MenuConfirm
            } else {
                SfxEvent::MenuMove
            });
        }
        if input.is_just_pressed(Key::Right)
            && let Some(item) = selected_item
        {
            self.activate_setting_next(item, false);
            self.pending_sfx.push(if item == SettingItem::Back {
                SfxEvent::MenuConfirm
            } else {
                SfxEvent::MenuMove
            });
        }
        if input.is_just_pressed(Key::Confirm)
            && let Some(item) = selected_item
        {
            self.activate_setting_next(item, true);
            self.pending_sfx.push(SfxEvent::MenuConfirm);
        }
        if input.is_just_pressed(Key::Escape) {
            self.pending_sfx.push(SfxEvent::MenuMove);
            self.screen = self.settings_return_screen;
        }
    }

    //------------[Handle pause menu navigation]-------------------
    fn update_pause_screen(&mut self, input: &InputState) {
        step_cursor(&mut self.pause_selected, 3, input, &mut self.pending_sfx);
        if input.is_just_pressed(Key::Confirm) {
            self.pending_sfx.push(SfxEvent::MenuConfirm);
            match self.pause_selected {
                0 => self.request_resume_game = true,
                1 => {
                    self.settings_return_screen = MenuScreen::Pause;
                    self.screen = MenuScreen::Settings;
                    self.settings_selected = 0;
                }
                2 => {
                    self.screen = MenuScreen::Main;
                    self.main_selected = 0;
                }
                _ => {}
            }
        }
        if input.is_just_pressed(Key::Escape) {
            self.pending_sfx.push(SfxEvent::MenuMove);
            self.request_resume_game = true;
        }
    }

    //------------[Handle level complete screen navigation]-------------------
    fn update_level_complete_screen(&mut self, input: &InputState) {
        step_cursor(&mut self.complete_selected, 3, input, &mut self.pending_sfx);
        if input.is_just_pressed(Key::Confirm) {
            self.pending_sfx.push(SfxEvent::MenuConfirm);
            match self.complete_selected {
                0 => self.request_restart_level = true,
                1 => {
                    self.refresh_maps();
                    self.screen = MenuScreen::MapSelect;
                    self.map_selected = 0;
                }
                2 => self.screen = MenuScreen::Main,
                _ => {}
            }
        }
        if input.is_just_pressed(Key::Escape) {
            self.pending_sfx.push(SfxEvent::MenuMove);
            self.screen = MenuScreen::Main;
        }
    }

    //------------[Process menu input for the active screen]-------------------
    pub fn update(&mut self, input: &InputState, _window_size: Vec2, _viewport_size: Vec2) {
        self.request_start_game = false;
        self.request_restart_level = false;
        self.request_resume_game = false;
        self.request_exit = false;
        self.settings_changed = false;

        match self.screen {
            MenuScreen::Main => self.update_main_screen(input),
            MenuScreen::MapSelect => self.update_map_select_screen(input),
            MenuScreen::Settings => self.update_settings_screen(input),
            MenuScreen::Pause => self.update_pause_screen(input),
            MenuScreen::LevelComplete => self.update_level_complete_screen(input),
        }
    }
}

#[cfg(test)]
mod tests;
