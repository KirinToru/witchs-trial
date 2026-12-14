//! # Witch's Trial Engine and API
//!
//! 2D precision platformer engine built with `wgpu` and `winit`.
//!
//! ## Subsystems
//!
//! - [`engine`]: 2D hardware renderer, input state bitmask, timers, textures, and debug fonts.
//! - [`game`]: Orchestrator managing map state, player entity, 512x288 camera tracking, and HUD.
//! - [`player`]: Kinematic controller, FSM states, sub-stepped AABB collision resolution, and animation.
//! - [`map`]: Tiled TMX XML parser, dynamic tilesets, UV coordinates, and merged colliders.
//! - [`menu`]: Keyboard-driven UI screens, settings persistence, and pause overlay.
//! - [`physics`]: Axis-Aligned Bounding Box (AABB) intersection and pushable crate physics.

mod engine;
mod game;
mod map;
mod menu;
mod physics;
mod player;

use std::sync::Arc;
use std::time::{Duration, Instant};
use glam::Vec2;
use winit::application::ApplicationHandler;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Fullscreen, Window, WindowId, WindowLevel};

use crate::engine::{
    AudioSystem, FrameLimiter, GraphicsBackendOption, InputState, Key, MusicTrack, TimeAccumulator,
    UI_VIEWPORT_SIZE, WgpuRenderer,
};
use crate::game::{Game, PendingMapTransition};
use crate::map::{TmxMap, normalize_map_path};
use crate::menu::{LevelStats, MenuScreen, MenuSystem, TimestepMode, WindowDisplayMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppState {
    Menu,
    Playing,
}

struct App {
    renderer: Option<WgpuRenderer>,
    game: Option<Game>,
    menu: MenuSystem,
    audio: AudioSystem,
    state: AppState,
    input: InputState,
    time: TimeAccumulator,
    frame_limiter: FrameLimiter,
    last_frame_instant: Instant,
    last_windowed_size: PhysicalSize<u32>,
    last_windowed_pos: Option<PhysicalPosition<i32>>,
    window_focused: bool,
    restore_exclusive_on_focus: bool,
}

impl App {
    //------------[Parse optional CLI graphics backend override flag]-------------------
    fn parse_cli_backend() -> Option<GraphicsBackendOption> {
        let args: Vec<String> = std::env::args().collect();
        for pair in args.windows(2) {
            if pair[0] == "--backend" || pair[0] == "-b" {
                return match pair[1].to_lowercase().as_str() {
                    "vulkan" | "vk" => Some(GraphicsBackendOption::Vulkan),
                    "dx12" | "directx" | "directx12" | "d3d12" => {
                        Some(GraphicsBackendOption::DirectX12)
                    }
                    "opengl" | "gl" => Some(GraphicsBackendOption::OpenGL),
                    "metal" => Some(GraphicsBackendOption::Metal),
                    "auto" => Some(GraphicsBackendOption::Auto),
                    _ => None,
                };
            }
        }
        None
    }

    //------------[Parse optional developer CLI map override flag (--map / -m)]-------------------
    fn parse_cli_map() -> Option<String> {
        let args: Vec<String> = std::env::args().collect();
        for pair in args.windows(2) {
            if pair[0] == "--map" || pair[0] == "-m" {
                let normalized = normalize_map_path(&pair[1]);
                if !normalized.is_empty() {
                    return Some(normalized);
                }
            }
        }
        None
    }

    //------------[Create application instance with saved settings, CLI overrides, and audio]-------------------
    pub fn new() -> Self {
        let mut menu = MenuSystem::new();
        if let Some(backend) = Self::parse_cli_backend() {
            menu.settings.graphics_backend = backend;
        }
        if let Some(cli_map) = Self::parse_cli_map() {
            log::info!("Developer CLI --map override active: {}", cli_map);
            menu.set_start_map_override(&cli_map);
        }
        let initial_hz = menu.settings.timestep_mode.hz().unwrap_or(60.0);

        let mut audio = AudioSystem::new();
        audio.set_music_volume(menu.settings.music_volume);
        audio.set_sfx_volume(menu.settings.sfx_volume);

        Self {
            renderer: None,
            game: None,
            menu,
            audio,
            state: AppState::Menu,
            input: InputState::new(),
            time: TimeAccumulator::new(initial_hz),
            frame_limiter: FrameLimiter::new(),
            last_frame_instant: Instant::now(),
            last_windowed_size: PhysicalSize::new(1280, 720),
            last_windowed_pos: None,
            window_focused: true,
            restore_exclusive_on_focus: false,
        }
    }

    //------------[Apply borderless fullscreen safely without blocking Windows Alt+Tab]-------------------
    fn apply_borderless_mode(window: &Window, event_loop: &ActiveEventLoop) {
        #[cfg(target_os = "windows")]
        {
            // Avoid winit Fullscreen::Borderless on Windows because it can set HWND_TOPMOST
            window.set_fullscreen(None);
            window.set_maximized(false);
            window.set_decorations(false);
            window.set_window_level(WindowLevel::Normal);

            if let Some(monitor) = window
                .current_monitor()
                .or_else(|| event_loop.primary_monitor())
                .or_else(|| event_loop.available_monitors().next())
            {
                window.set_outer_position(monitor.position());
                let _ = window.request_inner_size(monitor.size());
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = event_loop;
            window.set_decorations(true);
            window.set_window_level(WindowLevel::Normal);
            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
        }
    }

    //------------[Apply requested display mode to application window]-------------------
    fn apply_window_mode(
        window: &Window,
        event_loop: &ActiveEventLoop,
        mode: WindowDisplayMode,
        last_windowed_size: PhysicalSize<u32>,
        last_windowed_pos: Option<PhysicalPosition<i32>>,
    ) {
        // Never leave the game window pinned above other applications
        window.set_window_level(WindowLevel::Normal);

        match mode {
            WindowDisplayMode::Windowed => {
                window.set_fullscreen(None);
                window.set_maximized(false);
                window.set_decorations(true);
                window.set_window_level(WindowLevel::Normal);
                let _ = window.request_inner_size(last_windowed_size);

                // Restore saved window position or center on active monitor so title bar stays visible
                if let Some(pos) = last_windowed_pos {
                    window.set_outer_position(pos);
                } else if let Some(monitor) = window
                    .current_monitor()
                    .or_else(|| event_loop.primary_monitor())
                    .or_else(|| event_loop.available_monitors().next())
                {
                    let mon_pos = monitor.position();
                    let mon_size = monitor.size();
                    let offset_x =
                        (mon_size.width.saturating_sub(last_windowed_size.width) / 2) as i32;
                    let offset_y =
                        (mon_size.height.saturating_sub(last_windowed_size.height) / 2) as i32;
                    window.set_outer_position(PhysicalPosition::new(
                        mon_pos.x + offset_x,
                        mon_pos.y + offset_y,
                    ));
                }
            }
            WindowDisplayMode::Borderless => {
                Self::apply_borderless_mode(window, event_loop);
            }
            WindowDisplayMode::Exclusive => {
                let monitor = window
                    .current_monitor()
                    .or_else(|| event_loop.primary_monitor())
                    .or_else(|| event_loop.available_monitors().next());
                let video_mode = monitor.and_then(|m| m.video_modes().next());
                if let Some(m) = video_mode {
                    window.set_decorations(false);
                    window.set_fullscreen(Some(Fullscreen::Exclusive(m)));
                } else {
                    Self::apply_borderless_mode(window, event_loop);
                }
            }
        }
    }

    //------------[Check whether active menu is layered over the paused world]-------------------
    fn is_paused_view(&self) -> bool {
        self.menu.screen == MenuScreen::Pause
            || (self.menu.screen == MenuScreen::Settings
                && self.menu.settings_return_screen == MenuScreen::Pause)
    }

    //------------[Keep background music track and pause state aligned with active screen]-------------------
    fn sync_music(&mut self) {
        match self.state {
            AppState::Playing => {
                // Resume level track in place when returning from pause; load only when switching tracks
                if self.audio.current_track() == Some(MusicTrack::Level) {
                    self.audio.set_music_paused(false);
                } else {
                    self.audio.play_music(MusicTrack::Level);
                }
            }
            AppState::Menu => {
                if self.is_paused_view() {
                    // Hold level track loaded and paused at its exact playback position
                    self.audio.set_music_paused(true);
                } else {
                    self.audio.play_music(MusicTrack::Menu);
                }
            }
        }
    }

    //------------[Synchronize active game flags and labels with menu settings]-------------------
    fn sync_game_settings(&mut self) {
        if let Some(game) = &mut self.game {
            game.current_window_mode = self.menu.settings.window_mode.label().to_string();
            game.timestep_mode_name = self.menu.settings.timestep_mode.label().to_string();
            game.step_hz = self.menu.settings.timestep_mode.hz().unwrap_or(0.0);
            game.auto_bhop = self.menu.settings.auto_bhop;
        }
    }

    //------------[Drain queued player sound effects into audio mixer]-------------------
    fn drain_player_sfx(&mut self) {
        if let Some(game) = &mut self.game {
            for sfx in game.player.pending_sfx.drain(..) {
                self.audio.play_sfx(sfx);
            }
        }
    }

    //------------[Apply modified settings immediately to renderer, audio, and timestep]-------------------
    fn apply_changed_settings(&mut self, event_loop: &ActiveEventLoop) {
        self.restore_exclusive_on_focus = false;
        if let Some(renderer) = &mut self.renderer {
            Self::apply_window_mode(
                &renderer.window,
                event_loop,
                self.menu.settings.window_mode,
                self.last_windowed_size,
                self.last_windowed_pos,
            );
            renderer.set_vsync(self.menu.settings.vsync);
            renderer.set_shader_mode(self.menu.settings.shader_mode);
        }
        self.audio.set_music_volume(self.menu.settings.music_volume);
        self.audio.set_sfx_volume(self.menu.settings.sfx_volume);
        self.sync_game_settings();
        if let Some(hz) = self.menu.settings.timestep_mode.hz() {
            self.time.set_hz(hz);
        }
        self.time.reset_accumulator();
        self.frame_limiter.reset();
    }

    //------------[Update active menu screen and handle start, resume, and settings requests]-------------------
    fn handle_menu_update(&mut self, event_loop: &ActiveEventLoop) -> bool {
        let window_size = self
            .renderer
            .as_ref()
            .map(WgpuRenderer::window_size)
            .unwrap_or_else(|| Vec2::new(1280.0, 720.0));

        self.menu.update(&self.input, window_size, UI_VIEWPORT_SIZE);
        for sfx in self.menu.pending_sfx.drain(..) {
            self.audio.play_sfx(sfx);
        }

        if self.menu.request_start_game {
            if let (Some(game), Some(renderer)) = (&mut self.game, &self.renderer)
                && let Some(map_path) = self.menu.selected_map_path.clone()
                && let Err(err) = game.change_map(&map_path, renderer)
            {
                log::error!("Error loading map {}: {}", map_path, err);
            }
            self.sync_game_settings();
            self.state = AppState::Playing;
            self.time.reset_accumulator();
        }

        if self.menu.request_restart_level {
            if let (Some(game), Some(renderer)) = (&mut self.game, &self.renderer) {
                if game.current_map_path != game.entry_map_path {
                    let entry = game.entry_map_path.clone();
                    if let Err(err) = game.change_map(&entry, renderer) {
                        log::error!("Error reloading entry map {}: {}", entry, err);
                    }
                } else {
                    game.full_restart();
                }
            }
            self.sync_game_settings();
            self.state = AppState::Playing;
            self.time.reset_accumulator();
        }

        if self.menu.request_exit {
            event_loop.exit();
            return true;
        }

        if self.menu.request_resume_game {
            self.state = AppState::Playing;
            self.time.reset_accumulator();
            self.input.clear_frame_edges();
        }

        if self.menu.settings_changed {
            self.apply_changed_settings(event_loop);
        }

        // Sync background music track and pause status with active screen
        self.sync_music();
        if self.state == AppState::Menu {
            self.time.reset_accumulator();
        }

        self.input.clear_frame_edges();
        false
    }

    //------------[Execute any deferred room, checkpoint, or restart map transition]-------------------
    fn process_pending_map_transition(&mut self) {
        let transition = self
            .game
            .as_mut()
            .and_then(|game| game.pending_map_transition.take());
        let (Some(transition), Some(game), Some(renderer)) =
            (transition, &mut self.game, &self.renderer)
        else {
            return;
        };

        match transition {
            PendingMapTransition::Door {
                target_map,
                target_door,
            } => match TmxMap::load_from_file(&target_map, renderer) {
                Ok(new_map) => game.apply_door_transition(new_map, target_map, &target_door),
                Err(err) => {
                    log::error!("Failed to load door target map {}: {}", target_map, err);
                    game.fade_alpha = 0.0;
                }
            },
            PendingMapTransition::CheckpointMap { target_map } => {
                match TmxMap::load_from_file(&target_map, renderer) {
                    Ok(new_map) => game.apply_checkpoint_map_transition(new_map, target_map),
                    Err(err) => {
                        log::error!(
                            "Failed to load checkpoint target map {}: {}",
                            target_map,
                            err
                        );
                        game.fade_alpha = 0.0;
                    }
                }
            }
            PendingMapTransition::FullRestart { target_map } => {
                match TmxMap::load_from_file(&target_map, renderer) {
                    Ok(new_map) => game.apply_full_restart_map(new_map, target_map),
                    Err(err) => {
                        log::error!("Failed to load restart entry map {}: {}", target_map, err);
                        game.fade_alpha = 0.0;
                    }
                }
            }
        }
        self.time.reset_accumulator();
    }

    //------------[Advance gameplay simulation, note pause, transitions, and level completion checks]-------------------
    fn handle_playing_update(&mut self, frame_duration: f32) {
        let (note_open, level_just_finished) = self
            .game
            .as_ref()
            .map(|g| (g.is_note_open(), g.level_finished))
            .unwrap_or((false, false));

        if level_just_finished {
            self.drain_player_sfx();
            if let Some(game) = &self.game {
                self.menu.level_stats = Some(LevelStats {
                    time_secs: game.level_time,
                    deaths: game.deaths_count,
                    jumps: game.player.jumps_count,
                    dashes: game.player.dashes_count,
                });
                self.menu.next_level_path = self
                    .menu
                    .level_config
                    .next_map_for(&game.current_map_path);
                self.menu.complete_selected = 0;
            }
            self.menu.screen = MenuScreen::LevelComplete;
            self.state = AppState::Menu;
            self.sync_music();
            self.time.reset_accumulator();
            self.input.clear_frame_edges();
            return;
        }

        if self.input.is_just_pressed(Key::Escape) && !note_open {
            self.state = AppState::Menu;
            self.menu.screen = MenuScreen::Pause;
            self.menu.pause_selected = 0;
            self.sync_music();
            self.time.reset_accumulator();
            self.input.clear_frame_edges();
            return;
        }

        self.sync_music();
        self.sync_game_settings();

        if note_open {
            // Freeze fixed-timestep backlog and poll close key immediately
            self.time.reset_accumulator();
            if let Some(game) = &mut self.game {
                game.update(0.0, &self.input);
            }
            self.drain_player_sfx();
            self.input.clear_frame_edges();
            return;
        }

        match self.menu.settings.timestep_mode {
            TimestepMode::Dynamic => {
                self.time.reset_accumulator();
                let dt = frame_duration.min(0.05);
                if let Some(game) = &mut self.game {
                    game.update(dt, &self.input);
                }
                self.drain_player_sfx();
                self.input.clear_frame_edges();
                self.process_pending_map_transition();
            }
            mode => {
                if let Some(hz) = mode.hz() {
                    self.time.set_hz(hz);
                }
                let dt = self.time.dt();
                while self.time.step() {
                    let (opened_note, has_transition) = if let Some(game) = &mut self.game {
                        game.update(dt, &self.input);
                        (game.is_note_open(), game.pending_map_transition.is_some())
                    } else {
                        (false, false)
                    };
                    self.drain_player_sfx();
                    self.input.clear_frame_edges();
                    if has_transition {
                        self.process_pending_map_transition();
                        break;
                    }
                    if opened_note {
                        self.time.reset_accumulator();
                        break;
                    }
                }
            }
        }
    }

    //------------[Render active menu or playing frame to GPU]-------------------
    fn render_frame(&mut self) {
        let is_paused_view = self.is_paused_view();
        let (Some(renderer), Some(game)) = (&mut self.renderer, &self.game) else {
            return;
        };

        let win_size = renderer.window.inner_size();
        if win_size.width == 0
            || win_size.height == 0
            || renderer.window.is_minimized() == Some(true)
        {
            std::thread::sleep(Duration::from_millis(8));
            return;
        }

        renderer.begin_frame();
        let alpha = match self.menu.settings.timestep_mode {
            TimestepMode::Dynamic => 1.0,
            _ => self.time.alpha(),
        };

        match self.state {
            AppState::Menu => {
                if is_paused_view {
                    // Phase 1 (World): frozen world keeps its 2D point lighting
                    game.render_world(renderer, alpha);

                    // Phase 2 (Overlay): full-bright F3 world overlays and Pause/Settings menus get PSX/CRT
                    renderer.begin_overlay_phase();
                    game.render_overlay(renderer, alpha);
                    renderer.set_camera(Vec2::ZERO, UI_VIEWPORT_SIZE);
                    self.menu.render(renderer, UI_VIEWPORT_SIZE);

                    // Phase 3 (Ui): sharp [F3 DEBUG] text HUD directly on swapchain
                    if game.debug_mode {
                        renderer.begin_ui_phase();
                        game.render_ui(renderer);
                    }
                } else {
                    // Standalone menus stay 100% bright (lighting disabled) with PSX/CRT/OFF shader applied
                    renderer.set_world_lights(false, Vec2::ZERO, UI_VIEWPORT_SIZE, &[]);
                    renderer.set_camera(Vec2::ZERO, UI_VIEWPORT_SIZE);
                    self.menu.render(renderer, UI_VIEWPORT_SIZE);
                }
            }
            AppState::Playing => {
                game.render(renderer, alpha);
            }
        }

        // Yield briefly when frame presentation is skipped to avoid spin-looping under Poll
        if !renderer.end_frame() {
            std::thread::sleep(Duration::from_millis(4));
        }
    }
}

impl ApplicationHandler for App {
    //------------[Create window, renderer, and initial game state on resume]-------------------
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.renderer.is_some() {
            return;
        }

        let window_attributes = Window::default_attributes()
            .with_title("Witch's Trial")
            .with_inner_size(winit::dpi::LogicalSize::new(1280.0, 720.0));

        let window = Arc::new(
            event_loop
                .create_window(window_attributes)
                .expect("Failed to create window"),
        );

        window.set_window_level(WindowLevel::Normal);

        if matches!(
            self.menu.settings.window_mode,
            WindowDisplayMode::Borderless | WindowDisplayMode::Exclusive
        ) {
            Self::apply_window_mode(
                &window,
                event_loop,
                self.menu.settings.window_mode,
                self.last_windowed_size,
                self.last_windowed_pos,
            );
        } else if let Ok(pos) = window.outer_position()
            && pos.x > -10_000
            && pos.y > -10_000
        {
            self.last_windowed_pos = Some(pos);
        }

        let mut renderer =
            WgpuRenderer::new_with_backend(window, self.menu.settings.graphics_backend);
        renderer.set_vsync(self.menu.settings.vsync);
        renderer.set_shader_mode(self.menu.settings.shader_mode);

        let current_size = renderer.window.inner_size();
        if current_size.width > 0
            && current_size.height > 0
            && (current_size.width != renderer.surface_config.width
                || current_size.height != renderer.surface_config.height)
        {
            renderer.resize(current_size);
        }

        let default_map = self.menu.start_map_path.clone();

        let mut game = match Game::new(&default_map, &renderer) {
            Ok(g) => g,
            Err(err) => {
                log::error!("Error initializing game: {}", err);
                event_loop.exit();
                return;
            }
        };

        game.active_backend_name = renderer.active_backend_name.clone();
        self.renderer = Some(renderer);
        self.game = Some(game);
        self.sync_game_settings();
    }

    //------------[Dispatch winit window and keyboard events]-------------------
    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(focused) => {
                self.window_focused = focused;
                self.time.reset_accumulator();
                self.frame_limiter.reset();
                self.last_frame_instant = Instant::now();

                if !focused {
                    // Release all held keys on focus loss so character never gets stuck moving
                    self.input.clear_all();
                    if let Some(renderer) = &self.renderer {
                        renderer.window.set_window_level(WindowLevel::Normal);
                        // Drop Exclusive Fullscreen and minimize on Alt+Tab so other apps appear immediately
                        if self.menu.settings.window_mode == WindowDisplayMode::Exclusive {
                            renderer.window.set_fullscreen(None);
                            renderer.window.set_minimized(true);
                            self.restore_exclusive_on_focus = true;
                        }
                    }
                } else if self.restore_exclusive_on_focus {
                    self.restore_exclusive_on_focus = false;
                    if self.menu.settings.window_mode == WindowDisplayMode::Exclusive
                        && let Some(renderer) = &self.renderer
                    {
                        Self::apply_window_mode(
                            &renderer.window,
                            event_loop,
                            self.menu.settings.window_mode,
                            self.last_windowed_size,
                            self.last_windowed_pos,
                        );
                    }
                }
            }
            WindowEvent::Moved(physical_pos) => {
                // Remember valid windowed coordinates while ignoring Win32 minimized sentinel (-32000)
                if let Some(renderer) = &self.renderer
                    && self.menu.settings.window_mode == WindowDisplayMode::Windowed
                    && renderer.window.fullscreen().is_none()
                    && renderer.window.is_minimized() != Some(true)
                    && physical_pos.x > -10_000
                    && physical_pos.y > -10_000
                {
                    self.last_windowed_pos = Some(physical_pos);
                }
            }
            WindowEvent::Resized(physical_size) => {
                if let Some(renderer) = &mut self.renderer {
                    if self.menu.settings.window_mode == WindowDisplayMode::Windowed
                        && renderer.window.fullscreen().is_none()
                        && physical_size.width > 0
                        && physical_size.height > 0
                    {
                        self.last_windowed_size = physical_size;
                    }
                    renderer.resize(physical_size);
                }
            }
            WindowEvent::KeyboardInput {
                event: key_event, ..
            } => {
                self.input
                    .on_key_event(key_event.physical_key, key_event.state);

                // Quick F4 window display mode toggle saved immediately
                if self.input.is_just_pressed(Key::ToggleFullscreen) {
                    self.restore_exclusive_on_focus = false;
                    self.menu.settings.window_mode = self.menu.settings.window_mode.next();
                    self.menu.settings.save();
                    if let Some(renderer) = &self.renderer {
                        Self::apply_window_mode(
                            &renderer.window,
                            event_loop,
                            self.menu.settings.window_mode,
                            self.last_windowed_size,
                            self.last_windowed_pos,
                        );
                    }
                    if let Some(game) = &mut self.game {
                        game.current_window_mode =
                            self.menu.settings.window_mode.label().to_string();
                    }
                    self.frame_limiter.reset();
                }
            }
            WindowEvent::RedrawRequested => self.render_frame(),
            _ => {}
        }
    }

    //------------[Advance main loop step, frame pacing, and request redraw]-------------------
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Yield cleanly when unfocused so Alt+Tab is instant and background GPU load stays minimal
        if !self.window_focused {
            self.time.reset_accumulator();
            self.frame_limiter.reset();
            self.last_frame_instant = Instant::now();
            std::thread::sleep(Duration::from_millis(16));
            return;
        }

        let now = Instant::now();
        let frame_duration = now.duration_since(self.last_frame_instant).as_secs_f32();
        self.last_frame_instant = now;

        self.time.update();
        if let Some(game) = &mut self.game {
            game.record_render_frame(frame_duration);
        }

        match self.state {
            AppState::Menu => {
                if self.handle_menu_update(event_loop) {
                    return;
                }
            }
            AppState::Playing => self.handle_playing_update(frame_duration),
        }

        // Frame rate limiter (VSync, Match Timestep, or explicit FPS cap)
        let target_fps = if self.menu.settings.vsync {
            None
        } else if self.menu.settings.match_timestep {
            self.menu.settings.timestep_mode.hz().map(|hz| hz as u32)
        } else {
            self.menu.settings.fps_lock.target_fps()
        };

        self.frame_limiter.set_target_fps(target_fps);
        self.frame_limiter.wait_remaining(now);

        if let Some(renderer) = &self.renderer {
            renderer.window.request_redraw();
        }
    }
}

//------------[Application entry point]-------------------
fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = App::new();
    event_loop.run_app(&mut app)?;
    Ok(())
}
