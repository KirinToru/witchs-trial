use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::{InputState, ShaderMode};
use crate::menu::{GameSettings, MenuScreen, MenuSystem, SettingItem};

//------------[Helper creating single-key press input state]-------------------
fn press_key(code: KeyCode) -> InputState {
    let mut input = InputState::new();
    input.on_key_event(PhysicalKey::Code(code), ElementState::Pressed);
    input
}

//------------[Verify ShaderMode cycling (PSX/CRT/OFF), labels, codes, and menu controls]-------------------
#[test]
fn test_shader_mode_setting_cycle() {
    // 1. Default shader mode must be PSX and enum helpers must match spec
    assert_eq!(GameSettings::default().shader_mode, ShaderMode::Psx);
    assert_eq!(ShaderMode::Off.as_u32(), 0);
    assert_eq!(ShaderMode::Psx.as_u32(), 1);
    assert_eq!(ShaderMode::Crt.as_u32(), 2);
    assert_eq!(ShaderMode::Psx.label(), "PSX");
    assert_eq!(ShaderMode::Crt.label(), "CRT");
    assert_eq!(ShaderMode::Off.label(), "OFF");

    let mut menu = MenuSystem::new();
    menu.settings.shader_mode = ShaderMode::Psx;
    menu.screen = MenuScreen::Settings;

    // 2. SettingItem::Shader must be visible in settings list
    let visible = menu.visible_settings();
    let shader_idx = visible
        .iter()
        .position(|&item| item == SettingItem::Shader)
        .expect("Shader must be in visible settings");
    menu.settings_selected = shader_idx;
    let vp = Vec2::new(640.0, 360.0);

    // 3. Forward cycle via Right arrow: PSX -> CRT -> OFF -> PSX
    menu.update(&press_key(KeyCode::ArrowRight), vp, vp);
    assert_eq!(menu.settings.shader_mode, ShaderMode::Crt);
    assert!(menu.settings_changed);

    menu.update(&press_key(KeyCode::ArrowRight), vp, vp);
    assert_eq!(menu.settings.shader_mode, ShaderMode::Off);
    assert!(menu.settings_changed);

    menu.update(&press_key(KeyCode::ArrowRight), vp, vp);
    assert_eq!(menu.settings.shader_mode, ShaderMode::Psx);
    assert!(menu.settings_changed);

    // 4. Backward cycle via Left arrow: PSX -> OFF -> CRT -> PSX
    menu.update(&press_key(KeyCode::ArrowLeft), vp, vp);
    assert_eq!(menu.settings.shader_mode, ShaderMode::Off);
    assert!(menu.settings_changed);

    menu.update(&press_key(KeyCode::ArrowLeft), vp, vp);
    assert_eq!(menu.settings.shader_mode, ShaderMode::Crt);
    assert!(menu.settings_changed);

    menu.update(&press_key(KeyCode::ArrowLeft), vp, vp);
    assert_eq!(menu.settings.shader_mode, ShaderMode::Psx);
    assert!(menu.settings_changed);

    // 5. Enter and Space confirm keys also advance forward: PSX -> CRT -> OFF
    menu.update(&press_key(KeyCode::Enter), vp, vp);
    assert_eq!(menu.settings.shader_mode, ShaderMode::Crt);
    menu.update(&press_key(KeyCode::Space), vp, vp);
    assert_eq!(menu.settings.shader_mode, ShaderMode::Off);

    // 6. Changing shader mode does not require game restart
    assert_eq!(menu.settings.graphics_backend, menu.initial_backend);
}
