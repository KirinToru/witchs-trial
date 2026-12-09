use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::InputState;
use crate::physics::AABB;
use crate::player::render::compute_sprite_uv;
use crate::player::{Player, PlayerState};

//------------[Verify 4x10 Spritesheet UVs, 6-Frame Run, Heterochromia, Idle Blink, and Dash Sequence]-------------------
#[test]
fn test_spritesheet_uv_heterochromia_and_idle_blink() {
    let cols = 4.0;
    let rows = 10.0;
    let eps = 1e-6;

    // Run must expose all 6 looping frames (run1..run6)
    assert_eq!(PlayerState::Run.frame_count(), 6);
    assert!(PlayerState::Run.loops());

    // Dedicated left/right cells select col_base (right) or col_base + 1 (left) without UV flip
    let symmetric_cases = [
        (PlayerState::Idle, 0, 0, 0, 2.40),
        (PlayerState::Walk, 0, 0, 2, 0.11),
        (PlayerState::Walk, 1, 0, 3, 0.11),
        (PlayerState::Run, 0, 0, 4, 0.065),
        (PlayerState::Run, 1, 0, 5, 0.065),
        (PlayerState::Run, 2, 0, 6, 0.065),
        (PlayerState::Run, 3, 0, 7, 0.065),
        (PlayerState::Run, 4, 0, 8, 0.065),
        (PlayerState::Run, 5, 0, 9, 0.065),
        (PlayerState::JumpPrep, 0, 2, 0, 0.06),
        (PlayerState::Jump, 0, 2, 1, 0.11),
        (PlayerState::Fall, 0, 2, 2, 0.11),
        (PlayerState::DashFreeze, 0, 2, 3, 0.06),
        (PlayerState::Dash, 0, 2, 4, 0.045),
        (PlayerState::WallSlide, 0, 2, 5, 0.15),
        (PlayerState::Push, 0, 2, 6, 0.12),
        (PlayerState::Push, 1, 2, 7, 0.12),
    ];

    for (state, frame, expected_col_base, expected_row, expected_dur) in symmetric_cases {
        let (col_base, row, dur) = state.frame_params(frame);
        assert_eq!(col_base, expected_col_base);
        assert_eq!(row, expected_row);
        assert!((dur - expected_dur).abs() < eps);

        let expected_v0 = expected_row as f32 / rows;
        let expected_v1 = (expected_row as f32 + 1.0) / rows;

        // Facing right selects col_base without UV swap
        let expected_u0_r = expected_col_base as f32 / cols;
        let expected_u1_r = (expected_col_base as f32 + 1.0) / cols;
        let (u0_r, u1_r, v0_r, v1_r) = compute_sprite_uv(state, frame, 1.0);
        assert!((u0_r - expected_u0_r).abs() < eps && (u1_r - expected_u1_r).abs() < eps);
        assert!(u0_r < u1_r);
        assert!((v0_r - expected_v0).abs() < eps && (v1_r - expected_v1).abs() < eps);

        // Facing left selects col_base + 1 without UV swap (preserves left/right eye colors)
        let expected_u0_l = (expected_col_base as f32 + 1.0) / cols;
        let expected_u1_l = (expected_col_base as f32 + 2.0) / cols;
        let (u0_l, u1_l, v0_l, v1_l) = compute_sprite_uv(state, frame, -1.0);
        assert!((u0_l - expected_u0_l).abs() < eps && (u1_l - expected_u1_l).abs() < eps);
        assert!(u0_l < u1_l);
        assert!((v0_l - expected_v0).abs() < eps && (v1_l - expected_v1).abs() < eps);
    }

    // Idle blink frame 1 (col 0, row 1, closed eyes) has only col 0 and mirrors UV when facing left
    let (blink_col_base, blink_row, blink_dur) = PlayerState::Idle.frame_params(1);
    assert_eq!((blink_col_base, blink_row), (0, 1));
    assert!((blink_dur - 0.15).abs() < eps);

    let (u0_br, u1_br, v0_br, v1_br) = compute_sprite_uv(PlayerState::Idle, 1, 1.0);
    assert!((u0_br - 0.0).abs() < eps && (u1_br - 0.25).abs() < eps);
    assert!(u0_br < u1_br);
    assert!((v0_br - 1.0 / rows).abs() < eps && (v1_br - 2.0 / rows).abs() < eps);

    let (u0_bl, u1_bl, v0_bl, v1_bl) = compute_sprite_uv(PlayerState::Idle, 1, -1.0);
    assert!((u0_bl - 0.25).abs() < eps && (u1_bl - 0.0).abs() < eps);
    assert!(
        u0_bl > u1_bl,
        "closed-eye cell (col 0, row 1) must horizontally flip UVs when facing left"
    );
    assert!((v0_bl - 1.0 / rows).abs() < eps && (v1_bl - 2.0 / rows).abs() < eps);

    // Dash frame 1 and higher must clamp to (col_base 2, row 0 = jumpprep) without looping back
    assert!(!PlayerState::Dash.loops());
    assert_eq!(PlayerState::Dash.frame_params(1).0, 2);
    assert_eq!(PlayerState::Dash.frame_params(1).1, 0);
    assert_eq!(PlayerState::Dash.frame_params(2).1, 0);

    // Simulate real dash: DashFreeze (2, 3) -> Dash frame 0 (2, 4) -> frame 1 (2, 0) held
    let floor = vec![AABB::from_pos_size(Vec2::new(0.0, 200.0), Vec2::new(800.0, 32.0))];
    let mut player = Player::new_headless(Vec2::new(50.0, 200.0 - 26.0));
    player.grounded = true;

    let mut dash_input = InputState::new();
    dash_input.on_key_event(PhysicalKey::Code(KeyCode::ShiftLeft), ElementState::Pressed);
    let dt = 1.0 / 60.0;

    player.update(dt, &dash_input, &floor, &[], &[], &[], &[], &mut [], &mut []);
    assert_eq!(player.state, PlayerState::DashFreeze);
    assert_eq!(
        (
            player.state.frame_params(player.anim_frame).0,
            player.state.frame_params(player.anim_frame).1
        ),
        (2, 3)
    );

    dash_input.clear_frame_edges();
    // Finish 0.06s freeze and enter Dash frame 0 (col_base 2, row 4 = dash2)
    for _ in 0..3 {
        player.update(dt, &dash_input, &floor, &[], &[], &[], &[], &mut [], &mut []);
    }
    assert_eq!(player.state, PlayerState::Dash);
    assert_eq!(
        (
            player.state.frame_params(player.anim_frame).0,
            player.state.frame_params(player.anim_frame).1
        ),
        (2, 4)
    );

    // Advance past 0.045s so Dash moves to (col_base 2, row 0 = jumpprep) and holds it until end of dash
    let mut cells_after_transition = Vec::new();
    for _ in 0..10 {
        player.update(dt, &dash_input, &floor, &[], &[], &[], &[], &mut [], &mut []);
        if player.state == PlayerState::Dash {
            let (cb, r, _) = player.state.frame_params(player.anim_frame);
            cells_after_transition.push((cb, r));
        }
    }
    assert!(cells_after_transition.contains(&(2, 0)));
    let first_hold = cells_after_transition
        .iter()
        .position(|&cell| cell == (2, 0))
        .unwrap();
    assert!(
        cells_after_transition[first_hold..]
            .iter()
            .all(|&cell| cell == (2, 0)),
        "Dash must hold jumpprep (col_base 2, row 0) without looping back: {cells_after_transition:?}"
    );
}
