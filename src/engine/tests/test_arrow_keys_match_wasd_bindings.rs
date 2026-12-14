use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::{InputState, Key};

//------------[Verify Arrow Keys Map Identically to WASD Including Up/Interact Parity]-------------------
#[test]
fn test_arrow_keys_match_wasd_bindings() {
    let pairs: &[(KeyCode, KeyCode, &[Key])] = &[
        (KeyCode::KeyW, KeyCode::ArrowUp, &[Key::Up, Key::Interact]),
        (KeyCode::KeyS, KeyCode::ArrowDown, &[Key::Down]),
        (KeyCode::KeyA, KeyCode::ArrowLeft, &[Key::Left]),
        (KeyCode::KeyD, KeyCode::ArrowRight, &[Key::Right]),
    ];

    let all_keys = [
        Key::Left,
        Key::Right,
        Key::Up,
        Key::Down,
        Key::Jump,
        Key::Dash,
        Key::Interact,
        Key::Reset,
        Key::Escape,
        Key::ToggleDebug,
        Key::ToggleFullscreen,
        Key::Confirm,
    ];

    for &(wasd, arrow, expected_keys) in pairs {
        let mut wasd_state = InputState::new();
        let mut arrow_state = InputState::new();

        wasd_state.on_key_event(PhysicalKey::Code(wasd), ElementState::Pressed);
        arrow_state.on_key_event(PhysicalKey::Code(arrow), ElementState::Pressed);

        for &key in &all_keys {
            let expected = expected_keys.contains(&key);
            assert_eq!(
                wasd_state.is_pressed(key),
                expected,
                "{:?} pressed state mismatch for {:?}",
                wasd,
                key
            );
            assert_eq!(
                arrow_state.is_pressed(key),
                expected,
                "{:?} pressed state mismatch for {:?}",
                arrow,
                key
            );
            assert_eq!(
                wasd_state.is_just_pressed(key),
                arrow_state.is_just_pressed(key),
                "{:?} and {:?} just_pressed must match for {:?}",
                wasd,
                arrow,
                key
            );
        }

        // Verify release clears the exact same bits for both keys
        wasd_state.on_key_event(PhysicalKey::Code(wasd), ElementState::Released);
        arrow_state.on_key_event(PhysicalKey::Code(arrow), ElementState::Released);
        for &key in expected_keys {
            assert!(!wasd_state.is_pressed(key));
            assert!(!arrow_state.is_pressed(key));
        }
    }
}
