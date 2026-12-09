use glam::Vec2;
use crate::player::render::{
    cell_opaque_bounds, compute_sprite_render_rect, PLAYER_SPRITE_RENDER_SIZE,
};
use crate::player::PlayerState;

//------------[Verify Sprite Render Scale, Grounded Feet Alignment, and Flush Push/WallSlide Edges]-------------------
#[test]
fn test_sprite_render_alignment_and_size() {
    let collider_pos = Vec2::new(100.0, 200.0);
    let collider_size = Vec2::new(18.0, 26.0);
    let scale = PLAYER_SPRITE_RENDER_SIZE / 36.0;
    let eps = 1e-4;

    // 1. Verify visible Idle height sits cleanly above 32 px crates/tiles in 36-40 px range
    let (_, idle_size) =
        compute_sprite_render_rect(collider_pos, collider_size, PlayerState::Idle, 0, 1.0);
    assert_eq!(idle_size, Vec2::splat(PLAYER_SPRITE_RENDER_SIZE));
    assert!((idle_size.x - idle_size.y).abs() < eps);
    assert!(
        (36.0..=40.5).contains(&idle_size.y),
        "expected scaled sprite height in ~36-40 px, got {}",
        idle_size.y
    );

    // 2. Verify bottom of feet matches collider bottom across every state, frame (including run1..run6), and facing
    let all_states = [
        (PlayerState::Idle, 0),
        (PlayerState::Idle, 1),
        (PlayerState::Walk, 0),
        (PlayerState::Walk, 1),
        (PlayerState::Run, 0),
        (PlayerState::Run, 1),
        (PlayerState::Run, 2),
        (PlayerState::Run, 3),
        (PlayerState::Run, 4),
        (PlayerState::Run, 5),
        (PlayerState::Push, 0),
        (PlayerState::Push, 1),
        (PlayerState::JumpPrep, 0),
        (PlayerState::Jump, 0),
        (PlayerState::Fall, 0),
        (PlayerState::WallSlide, 0),
        (PlayerState::DashFreeze, 0),
        (PlayerState::Dash, 0),
        (PlayerState::Dash, 1),
    ];

    for (state, frame) in all_states {
        for facing in [1.0, -1.0] {
            let (render_pos, _) =
                compute_sprite_render_rect(collider_pos, collider_size, state, frame, facing);
            let (_, _, bottom_px) = cell_opaque_bounds(state, frame, facing);
            let visible_bottom = render_pos.y + bottom_px * scale;
            assert!(
                (visible_bottom - (collider_pos.y + collider_size.y)).abs() < eps,
                "feet floated/sank for {state:?} frame {frame} facing {facing}: got {visible_bottom}"
            );
        }
    }

    // 3. Verify Push hands touch crate edges without penetrating into the crate
    for frame in [0, 1] {
        let (pos_r, _) =
            compute_sprite_render_rect(collider_pos, collider_size, PlayerState::Push, frame, 1.0);
        let (_, right_px_r, _) = cell_opaque_bounds(PlayerState::Push, frame, 1.0);
        let hands_right = pos_r.x + right_px_r * scale;
        assert!(
            (hands_right - (collider_pos.x + collider_size.x)).abs() < eps,
            "Push right hands penetrated crate: {hands_right} vs {}",
            collider_pos.x + collider_size.x
        );

        let (pos_l, _) = compute_sprite_render_rect(
            collider_pos,
            collider_size,
            PlayerState::Push,
            frame,
            -1.0,
        );
        let (left_px_l, _, _) = cell_opaque_bounds(PlayerState::Push, frame, -1.0);
        let hands_left = pos_l.x + left_px_l * scale;
        assert!(
            (hands_left - collider_pos.x).abs() < eps,
            "Push left hands penetrated crate: {hands_left} vs {}",
            collider_pos.x
        );
    }

    // 4. Verify WallSlide hands touch wall edge without sinking into the wall
    let (ws_pos_r, _) =
        compute_sprite_render_rect(collider_pos, collider_size, PlayerState::WallSlide, 0, 1.0);
    let (_, ws_right_px, _) = cell_opaque_bounds(PlayerState::WallSlide, 0, 1.0);
    assert!(
        ((ws_pos_r.x + ws_right_px * scale) - (collider_pos.x + collider_size.x)).abs() < eps,
        "WallSlide right penetrated wall"
    );

    let (ws_pos_l, _) = compute_sprite_render_rect(
        collider_pos,
        collider_size,
        PlayerState::WallSlide,
        0,
        -1.0,
    );
    let (ws_left_px, _, _) = cell_opaque_bounds(PlayerState::WallSlide, 0, -1.0);
    assert!(
        ((ws_pos_l.x + ws_left_px * scale) - collider_pos.x).abs() < eps,
        "WallSlide left penetrated wall"
    );
}
