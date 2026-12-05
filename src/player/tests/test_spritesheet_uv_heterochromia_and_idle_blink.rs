use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::InputState;
use crate::physics::AABB;
use crate::player::render::compute_sprite_uv;
use crate::player::{Player, PlayerState};

//------------[Verify 2x14 Spritesheet UVs, Heterochromia, Idle Blink, and Dash Sequence]-------------------
#[test]
fn test_spritesheet_uv_heterochromia_and_idle_blink() {
    let rows = 14.0;
    let eps = 1e-6;

    // Dedicated left/right states and frames must select col 0 (right) or col 1 (left) with u0 < u1
    let symmetric_cases = [
        (PlayerState::Idle, 0, 0, 2.40),
        (PlayerState::Run, 0, 2, 0.075),
        (PlayerState::Run, 1, 3, 0.075),
        (PlayerState::Walk, 0, 4, 0.11),
        (PlayerState::Walk, 1, 5, 0.11),
        (PlayerState::JumpPrep, 0, 6, 0.06),
        (PlayerState::Jump, 0, 7, 0.11),
        (PlayerState::Fall, 0, 8, 0.11),
        (PlayerState::Push, 0, 9, 0.12),
        (PlayerState::Push, 1, 10, 0.12),
        (PlayerState::WallSlide, 0, 11, 0.15),
        (PlayerState::DashFreeze, 0, 12, 0.06),
        (PlayerState::Dash, 0, 13, 0.045),
    ];

    for (state, frame, expected_row, expected_dur) in symmetric_cases {
        let (row, dur) = state.frame_params(frame);
        assert_eq!(row, expected_row);
        assert!((dur - expected_dur).abs() < eps);

        let expected_v0 = expected_row as f32 / rows;
        let expected_v1 = (expected_row as f32 + 1.0) / rows;

        // Facing right selects col 0 without UV swap
        let (u0_r, u1_r, v0_r, v1_r) = compute_sprite_uv(state, frame, 1.0);
        assert!((u0_r - 0.0).abs() < eps && (u1_r - 0.5).abs() < eps);
        assert!(u0_r < u1_r);
        assert!((v0_r - expected_v0).abs() < eps && (v1_r - expected_v1).abs() < eps);

        // Facing left selects col 1 without UV swap (preserves left/right eye colors)
        let (u0_l, u1_l, v0_l, v1_l) = compute_sprite_uv(state, frame, -1.0);
        assert!((u0_l - 0.5).abs() < eps && (u1_l - 1.0).abs() < eps);
        assert!(u0_l < u1_l);
        assert!((v0_l - expected_v0).abs() < eps && (v1_l - expected_v1).abs() < eps);
    }

    // Idle blink frame 1 (row 1, closed eyes) has only col 0 and flips UV horizontally when left
    let (blink_row, blink_dur) = PlayerState::Idle.frame_params(1);
    assert_eq!(blink_row, 1);
    assert!((blink_dur - 0.15).abs() < eps);

    let (u0_br, u1_br, v0_br, v1_br) = compute_sprite_uv(PlayerState::Idle, 1, 1.0);
    assert!((u0_br - 0.0).abs() < eps && (u1_br - 0.5).abs() < eps);
    assert!(u0_br < u1_br);
    assert!((v0_br - 1.0 / rows).abs() < eps && (v1_br - 2.0 / rows).abs() < eps);

    let (u0_bl, u1_bl, v0_bl, v1_bl) = compute_sprite_uv(PlayerState::Idle, 1, -1.0);
    assert!((u0_bl - 0.5).abs() < eps && (u1_bl - 0.0).abs() < eps);
    assert!(
        u0_bl > u1_bl,
        "closed-eye row 1 must horizontally flip UVs when facing left"
    );
    assert!((v0_bl - 1.0 / rows).abs() < eps && (v1_bl - 2.0 / rows).abs() < eps);

    // Dash frame 1 and higher must clamp to row 6 (jumpprep) without looping back to dash2
    assert!(!PlayerState::Dash.loops());
    assert_eq!(PlayerState::Dash.frame_params(1).0, 6);
    assert_eq!(PlayerState::Dash.frame_params(2).0, 6);

    // Simulate real dash: DashFreeze (row 12) -> Dash frame 0 (row 13) -> frame 1 (row 6 held)
    let floor = vec![AABB::from_pos_size(Vec2::new(0.0, 200.0), Vec2::new(800.0, 32.0))];
    let mut player = Player::new_headless(Vec2::new(50.0, 200.0 - 26.0));
    player.grounded = true;

    let mut dash_input = InputState::new();
    dash_input.on_key_event(PhysicalKey::Code(KeyCode::ShiftLeft), ElementState::Pressed);
    let dt = 1.0 / 60.0;

    player.update(dt, &dash_input, &floor, &[], &[], &[], &[], &mut [], &mut []);
    assert_eq!(player.state, PlayerState::DashFreeze);
    assert_eq!(player.state.frame_params(player.anim_frame).0, 12);

    dash_input.clear_frame_edges();
    // Finish 0.06s freeze and enter Dash frame 0 (row 13 = dash2)
    for _ in 0..3 {
        player.update(dt, &dash_input, &floor, &[], &[], &[], &[], &mut [], &mut []);
    }
    assert_eq!(player.state, PlayerState::Dash);
    assert_eq!(player.state.frame_params(player.anim_frame).0, 13);

    // Advance past 0.045s so Dash moves to row 6 (jumpprep) and holds it until end of dash
    let mut rows_after_transition = Vec::new();
    for _ in 0..10 {
        player.update(dt, &dash_input, &floor, &[], &[], &[], &[], &mut [], &mut []);
        if player.state == PlayerState::Dash {
            rows_after_transition.push(player.state.frame_params(player.anim_frame).0);
        }
    }
    assert!(rows_after_transition.contains(&6));
    let first_six = rows_after_transition.iter().position(|&r| r == 6).unwrap();
    assert!(
        rows_after_transition[first_six..].iter().all(|&r| r == 6),
        "Dash must hold jumpprep (row 6) until the end without looping back: {rows_after_transition:?}"
    );
}
