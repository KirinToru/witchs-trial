use glam::Vec2;
use crate::engine::assets;
use crate::player::render::{
    PLAYER_SPRITE_RENDER_SIZE, compute_sprite_render_rect, compute_strip_uv,
};
use crate::player::sprites::{AnimClipMeta, SPRITE_CELL_SIZE, analyze_strip_rgba};
use crate::player::PlayerState;

//------------[Load and Analyze Real Bundled Witch Strip Metadata for Alignment Checks]-------------------
fn load_witch_meta(state: PlayerState) -> AnimClipMeta {
    let path = format!("assets/player/witch/{}", state.strip_id().file_name());
    let bytes = assets::load_bytes(&path)
        .unwrap_or_else(|e| panic!("failed to load {}: {}", path, e));
    let img = image::load_from_memory(&bytes)
        .unwrap_or_else(|e| panic!("failed to decode {}: {}", path, e));
    let rgba = img.to_rgba8();
    analyze_strip_rgba(&rgba, img.width(), img.height(), SPRITE_CELL_SIZE)
}

//------------[Verify Alpha-Measured Render Scale, Grounded Feet, and Flush Push/WallSlide Edges]-------------------
#[test]
fn test_sprite_render_alignment_and_size() {
    let collider_pos = Vec2::new(100.0, 200.0);
    let collider_size = Vec2::new(18.0, 26.0);
    let scale = PLAYER_SPRITE_RENDER_SIZE / SPRITE_CELL_SIZE as f32;
    let eps = 1e-4;

    // 1. Verify visible Idle size sits cleanly above 32 px crates/tiles in 36-40 px range
    let idle_meta = load_witch_meta(PlayerState::Idle);
    let (_, _, _, _, idle_bounds) = compute_strip_uv(&idle_meta, 0, 1.0);
    let (_, idle_size) =
        compute_sprite_render_rect(collider_pos, collider_size, PlayerState::Idle, idle_bounds, 1.0);
    assert_eq!(idle_size, Vec2::splat(PLAYER_SPRITE_RENDER_SIZE));
    assert!((idle_size.x - idle_size.y).abs() < eps);
    assert!(
        (36.0..=40.5).contains(&idle_size.y),
        "expected scaled sprite height in ~36-40 px, got {}",
        idle_size.y
    );

    // 2. Verify bottom of feet matches collider bottom across every bundled strip, frame, and facing
    let all_states = [
        PlayerState::Idle,
        PlayerState::Walk,
        PlayerState::Run,
        PlayerState::Push,
        PlayerState::JumpPrep,
        PlayerState::Jump,
        PlayerState::Fall,
        PlayerState::WallSlide,
        PlayerState::DashFreeze,
        PlayerState::Dash,
    ];

    for state in all_states {
        let meta = load_witch_meta(state);
        for frame in 0..meta.frame_count {
            for facing in [1.0, -1.0] {
                let (_, _, _, _, bounds) = compute_strip_uv(&meta, frame, facing);
                let (render_pos, _) =
                    compute_sprite_render_rect(collider_pos, collider_size, state, bounds, facing);
                let bottom_px = (bounds.max_y as u32 + 1) as f32;
                let visible_bottom = render_pos.y + bottom_px * scale;
                assert!(
                    (visible_bottom - (collider_pos.y + collider_size.y)).abs() < eps,
                    "feet floated/sank for {state:?} frame {frame} facing {facing}: got {visible_bottom}"
                );
            }
        }
    }

    // 3. Verify Push hands touch crate edges without penetrating into the crate
    let push_meta = load_witch_meta(PlayerState::Push);
    assert_eq!(push_meta.frame_count, 2);
    for frame in 0..push_meta.frame_count {
        let (_, _, _, _, bounds_r) = compute_strip_uv(&push_meta, frame, 1.0);
        let (pos_r, _) =
            compute_sprite_render_rect(collider_pos, collider_size, PlayerState::Push, bounds_r, 1.0);
        let hands_right = pos_r.x + (bounds_r.max_x as u32 + 1) as f32 * scale;
        assert!(
            (hands_right - (collider_pos.x + collider_size.x)).abs() < eps,
            "Push right hands penetrated crate: {hands_right} vs {}",
            collider_pos.x + collider_size.x
        );

        let (_, _, _, _, bounds_l) = compute_strip_uv(&push_meta, frame, -1.0);
        let (pos_l, _) = compute_sprite_render_rect(
            collider_pos,
            collider_size,
            PlayerState::Push,
            bounds_l,
            -1.0,
        );
        let hands_left = pos_l.x + bounds_l.min_x as f32 * scale;
        assert!(
            (hands_left - collider_pos.x).abs() < eps,
            "Push left hands penetrated crate: {hands_left} vs {}",
            collider_pos.x
        );
    }

    // 4. Verify WallSlide hands touch wall edge without sinking into the wall
    let ws_meta = load_witch_meta(PlayerState::WallSlide);
    let (_, _, _, _, ws_bounds_r) = compute_strip_uv(&ws_meta, 0, 1.0);
    let (ws_pos_r, _) = compute_sprite_render_rect(
        collider_pos,
        collider_size,
        PlayerState::WallSlide,
        ws_bounds_r,
        1.0,
    );
    let ws_right = ws_pos_r.x + (ws_bounds_r.max_x as u32 + 1) as f32 * scale;
    assert!(
        (ws_right - (collider_pos.x + collider_size.x)).abs() < eps,
        "WallSlide right penetrated wall"
    );

    let (_, _, _, _, ws_bounds_l) = compute_strip_uv(&ws_meta, 0, -1.0);
    let (ws_pos_l, _) = compute_sprite_render_rect(
        collider_pos,
        collider_size,
        PlayerState::WallSlide,
        ws_bounds_l,
        -1.0,
    );
    let ws_left = ws_pos_l.x + ws_bounds_l.min_x as f32 * scale;
    assert!(
        (ws_left - collider_pos.x).abs() < eps,
        "WallSlide left penetrated wall"
    );
}
