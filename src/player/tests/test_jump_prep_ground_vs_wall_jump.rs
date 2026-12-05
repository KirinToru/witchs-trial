use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::InputState;
use crate::physics::AABB;
use crate::player::{Player, PlayerState};

//------------[Verify JumpPrep Plays Briefly on Ground Jump and Skips on Wall Jump]-------------------
#[test]
fn test_jump_prep_ground_vs_wall_jump() {
    let floor_y = 200.0;
    let floor = vec![AABB::from_pos_size(
        Vec2::new(0.0, floor_y),
        Vec2::new(400.0, 32.0),
    )];
    let dt = 1.0 / 60.0;

    // 1. Ground jump must trigger JumpPrep immediately without delaying vertical velocity
    let mut ground_player = Player::new_headless(Vec2::new(100.0, floor_y - 26.0));
    ground_player.grounded = true;

    let mut jump_input = InputState::new();
    jump_input.on_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Pressed);
    ground_player.update(
        dt,
        &jump_input,
        &floor,
        &[],
        &[],
        &[],
        &[],
        &mut [],
        &mut [],
    );

    assert!(
        ground_player.vel.y < -400.0,
        "ground jump impulse must apply immediately with zero input delay"
    );
    assert_eq!(ground_player.state, PlayerState::JumpPrep);

    // Keep holding Jump until JumpPrep expires (0.06s = 4 ticks at 60 FPS)
    jump_input.clear_frame_edges();
    for _ in 0..4 {
        ground_player.update(
            dt,
            &jump_input,
            &floor,
            &[],
            &[],
            &[],
            &[],
            &mut [],
            &mut [],
        );
    }
    assert_eq!(ground_player.state, PlayerState::Jump);
    assert!(ground_player.vel.y < 0.0);

    // 2. Wall jump must skip JumpPrep and transition straight into Jump
    let right_wall = vec![AABB::from_pos_size(
        Vec2::new(118.0, 0.0),
        Vec2::new(32.0, 200.0),
    )];
    let mut wall_player = Player::new_headless(Vec2::new(100.0, 100.0));
    wall_player.walled_right = true;

    let mut wall_jump_input = InputState::new();
    wall_jump_input.on_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Pressed);
    wall_player.update(
        dt,
        &wall_jump_input,
        &right_wall,
        &[],
        &[],
        &[],
        &[],
        &mut [],
        &mut [],
    );

    assert_eq!(wall_player.state, PlayerState::Jump);
    assert_eq!(wall_player.jump_prep_timer, 0.0);
    assert!(wall_player.vel.y < 0.0);
}
