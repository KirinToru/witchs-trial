use glam::Vec2;
use crate::engine::InputState;
use crate::physics::AABB;
use crate::player::{Player, PlayerState};

//------------[Verify High FPS Dynamic Timestep Keeps Player Grounded and Idle Blink Cycle Stable]-------------------
#[test]
fn test_high_fps_dynamic_idle_stability() {
    // High Y coordinate (4200.0) exercises f32 precision limits where tiny dt steps risk underflow
    let floor_y = 4200.0;
    let floor = vec![AABB::from_pos_size(Vec2::new(0.0, floor_y), Vec2::new(400.0, 32.0))];

    let mut player = Player::new_headless(Vec2::new(100.0, floor_y - 26.0));
    player.grounded = true;

    let input = InputState::new();
    let dt = 1.0 / 3000.0;
    let mut frame_transitions = Vec::new();
    let mut prev_frame = player.anim_frame;

    // Simulate 3.0 seconds at 3000 FPS in Dynamic mode (9000 steps)
    for tick in 1..=9000 {
        player.update(dt, &input, &floor, &[], &[], &[], &[], &mut [], &mut []);

        // Ground contact and Idle state must stay stable without flickering to Fall
        assert!(player.grounded);
        assert_eq!(player.state, PlayerState::Idle);
        assert_eq!(player.vel.y, 0.0);

        if player.anim_frame != prev_frame {
            frame_transitions.push((tick, player.anim_frame));
            prev_frame = player.anim_frame;
        }
    }

    // Idle must perform one natural blink (0 -> 1 around 2.40s, 1 -> 0 around 2.55s)
    assert_eq!(frame_transitions.len(), 2);
    let (blink_start_tick, blink_start_frame) = frame_transitions[0];
    let (blink_end_tick, blink_end_frame) = frame_transitions[1];
    assert_eq!(blink_start_frame, 1);
    assert_eq!(blink_end_frame, 0);

    let blink_start_t = blink_start_tick as f32 * dt;
    let blink_end_t = blink_end_tick as f32 * dt;
    assert!(
        (2.38..=2.42).contains(&blink_start_t),
        "expected blink start near 2.40s, got {blink_start_t}s"
    );
    assert!(
        (2.53..=2.57).contains(&blink_end_t),
        "expected blink end near 2.55s, got {blink_end_t}s"
    );
    assert_eq!(player.anim_frame, 0);
}
