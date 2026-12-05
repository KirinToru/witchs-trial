use crate::player::render::compute_sprite_uv;
use crate::player::PlayerState;

//------------[Verify 2x14 Spritesheet UV Columns, Rows, Asymmetric Idle Blink, and Heterochromia]-------------------
#[test]
fn test_spritesheet_uv_heterochromia_and_idle_blink() {
    let rows = 14.0;
    let eps = 1e-6;

    // Dedicated left/right states must select col 0 (right) or col 1 (left) with u0 < u1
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
        (PlayerState::DashFreeze, 0, 6, 0.22),
        (PlayerState::Dash, 0, 12, 0.045),
        (PlayerState::Dash, 1, 13, 0.045),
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
    assert!(u0_bl > u1_bl, "closed-eye row 1 must horizontally flip UVs when facing left");
    assert!((v0_bl - 1.0 / rows).abs() < eps && (v1_bl - 2.0 / rows).abs() < eps);
}
