use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::InputState;
use crate::menu::{MenuScreen, MenuSystem};

//------------[Verify Direct Campaign Play Launch, CLI Map Override, and LevelComplete Flow]-------------------
#[test]
fn test_menu_map_select_flow() {
    let mut menu = MenuSystem::new();
    let mut input = InputState::new();
    let win = Vec2::new(1280.0, 720.0);
    let vp = Vec2::new(640.0, 360.0);

    assert_eq!(menu.screen, MenuScreen::Main);
    assert_eq!(menu.main_selected, 0);
    assert_eq!(menu.start_map_path, "assets/maps/demo.tmx");

    // 1. Confirming PLAY launches the campaign start map directly without a MapSelect screen
    input.on_key_event(PhysicalKey::Code(KeyCode::Enter), ElementState::Pressed);
    menu.update(&input, win, vp);
    assert!(menu.request_start_game);
    assert_eq!(
        menu.selected_map_path.as_deref(),
        Some("assets/maps/demo.tmx")
    );

    // 2. Developer CLI --map override replaces the map launched by PLAY
    menu.set_start_map_override("test_func.tmx");
    input.clear_all();
    input.on_key_event(PhysicalKey::Code(KeyCode::Enter), ElementState::Pressed);
    menu.update(&input, win, vp);
    assert!(menu.request_start_game);
    assert_eq!(
        menu.selected_map_path.as_deref(),
        Some("assets/maps/test_func.tmx")
    );

    // 3. LevelComplete offers Next Level when next_level_path is set, otherwise Play Again / Main Menu
    menu.screen = MenuScreen::LevelComplete;
    menu.next_level_path = Some("assets/maps/level2.tmx".to_string());
    menu.complete_selected = 0;
    input.clear_all();
    input.on_key_event(PhysicalKey::Code(KeyCode::Enter), ElementState::Pressed);
    menu.update(&input, win, vp);
    assert!(menu.request_start_game);
    assert_eq!(
        menu.selected_map_path.as_deref(),
        Some("assets/maps/level2.tmx")
    );

    menu.screen = MenuScreen::LevelComplete;
    menu.next_level_path = None;
    menu.complete_selected = 0;
    input.clear_all();
    input.on_key_event(PhysicalKey::Code(KeyCode::Enter), ElementState::Pressed);
    menu.update(&input, win, vp);
    assert!(menu.request_restart_level);
    assert!(!menu.request_start_game);
}
