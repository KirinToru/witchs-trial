use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::{InputState, assets};
use crate::physics::AABB;
use crate::player::render::compute_strip_uv;
use crate::player::sprites::{SPRITE_CELL_SIZE, analyze_strip_rgba};
use crate::player::state::AnimStripId;
use crate::player::{Player, PlayerState};

//------------[Verify Strip UVs, Heterochromia Left Fallback, Auto Frame Counts, and 0.15s DashFreeze Sequence]-------------------
#[test]
fn test_spritesheet_uv_heterochromia_and_idle_blink() {
    let eps = 1e-6;

    // 1. Analyze real idle.png (72x72, 2 frames: frame 0 has both rows, frame 1 has empty left cell)
    let idle_bytes = assets::load_bytes("assets/player/witch/idle.png")
        .expect("idle.png must load from assets");
    let idle_img = image::load_from_memory(&idle_bytes).expect("idle.png must decode");
    let idle_rgba = idle_img.to_rgba8();
    let idle_meta = analyze_strip_rgba(
        &idle_rgba,
        idle_img.width(),
        idle_img.height(),
        SPRITE_CELL_SIZE,
    );
    assert_eq!(idle_meta.frame_count, 2);
    assert!(idle_meta.has_left_row);
    assert!(!idle_meta.left_bounds[0].empty);
    assert!(idle_meta.left_bounds[1].empty);

    // Frame 0 uses row 0 (right) and row 1 (left) without UV flip so heterochromia eye colors stay intact
    let (u0_r, u1_r, v0_r, v1_r, b_r) = compute_strip_uv(&idle_meta, 0, 1.0);
    assert!((u0_r - 0.0).abs() < eps && (u1_r - 0.5).abs() < eps);
    assert!((v0_r - 0.0).abs() < eps && (v1_r - 0.5).abs() < eps);
    assert!(u0_r < u1_r);
    assert_eq!(b_r, idle_meta.right_bounds[0]);

    let (u0_l, u1_l, v0_l, v1_l, b_l) = compute_strip_uv(&idle_meta, 0, -1.0);
    assert!((u0_l - 0.0).abs() < eps && (u1_l - 0.5).abs() < eps);
    assert!((v0_l - 0.5).abs() < eps && (v1_l - 1.0).abs() < eps);
    assert!(u0_l < u1_l);
    assert_eq!(b_l, idle_meta.left_bounds[0]);

    // Frame 1 (idle2, closed eyes) has an empty left cell -> falls back to row 0 with mirrored UV and bounds
    let (u0_bl, u1_bl, v0_bl, v1_bl, b_bl) = compute_strip_uv(&idle_meta, 1, -1.0);
    assert!((u0_bl - 1.0).abs() < eps && (u1_bl - 0.5).abs() < eps);
    assert!(u0_bl > u1_bl, "empty left cell must mirror UV horizontally");
    assert!((v0_bl - 0.0).abs() < eps && (v1_bl - 0.5).abs() < eps);
    assert_eq!(b_bl, idle_meta.right_bounds[1].mirrored_x(SPRITE_CELL_SIZE));

    // 2. 1-row strip (e.g. 72x36) automatically mirrors row 0 when facing left
    let mut single_row = vec![0u8; (72 * 36 * 4) as usize];
    for x in 4..20 {
        let idx = ((35 * 72 + x) * 4) as usize;
        single_row[idx + 3] = 255;
    }
    let single_meta = analyze_strip_rgba(&single_row, 72, 36, SPRITE_CELL_SIZE);
    assert_eq!(single_meta.frame_count, 2);
    assert!(!single_meta.has_left_row);

    let (su0, su1, sv0, sv1, sb) = compute_strip_uv(&single_meta, 0, -1.0);
    assert!((su0 - 0.5).abs() < eps && (su1 - 0.0).abs() < eps);
    assert!(su0 > su1);
    assert!((sv0 - 0.0).abs() < eps && (sv1 - 1.0).abs() < eps);
    assert_eq!((sb.min_x, sb.max_x), (35 - 19, 35 - 4));

    // 3. Expanded 7-frame strip (252x72) automatically computes 7 frames and 1/7 UV slices
    let seven_rgba = vec![255u8; (252 * 72 * 4) as usize];
    let seven_meta = analyze_strip_rgba(&seven_rgba, 252, 72, SPRITE_CELL_SIZE);
    assert_eq!(seven_meta.frame_count, 7);
    let (u0_6, u1_6, v0_6, v1_6, _) = compute_strip_uv(&seven_meta, 6, 1.0);
    assert!((u0_6 - 6.0 / 7.0).abs() < eps && (u1_6 - 1.0).abs() < eps);
    assert!((v0_6 - 0.0).abs() < eps && (v1_6 - 0.5).abs() < eps);

    // 4. Verify DashFreeze (dash.png: dash1 0.075s -> dash2 0.075s) -> Dash (crouch.png held)
    assert_eq!(PlayerState::DashFreeze.strip_id(), AnimStripId::Dash);
    assert_eq!(PlayerState::Dash.strip_id(), AnimStripId::JumpPrep);
    assert_eq!(AnimStripId::JumpPrep.file_name(), "crouch.png");
    assert_eq!(AnimStripId::WallSlide.file_name(), "slide.png");
    assert!(!PlayerState::DashFreeze.loops());
    assert!(!PlayerState::Dash.loops());

    let floor = vec![AABB::from_pos_size(Vec2::new(0.0, 200.0), Vec2::new(800.0, 32.0))];
    let mut player = Player::new_headless(Vec2::new(50.0, 200.0 - 26.0));
    player.grounded = true;

    let mut dash_input = InputState::new();
    dash_input.on_key_event(PhysicalKey::Code(KeyCode::ShiftLeft), ElementState::Pressed);
    let dt = 1.0 / 60.0;

    // Tick 1: enters DashFreeze frame 0 (dash1)
    player.update(dt, &dash_input, &floor, &[], &[], &[], &[], &mut [], &mut []);
    assert_eq!(player.state, PlayerState::DashFreeze);
    assert_eq!(player.anim_frame, 0);

    dash_input.clear_frame_edges();
    let mut freeze_frames = vec![player.anim_frame];
    let mut dash_frames = Vec::new();
    for _ in 0..16 {
        player.update(dt, &dash_input, &floor, &[], &[], &[], &[], &mut [], &mut []);
        if player.state == PlayerState::DashFreeze {
            freeze_frames.push(player.anim_frame);
        } else if player.state == PlayerState::Dash {
            dash_frames.push(player.anim_frame);
        }
    }

    // DashFreeze must play frame 0 (dash1) then frame 1 (dash2) without looping back to 0
    assert!(freeze_frames.contains(&0));
    assert!(freeze_frames.contains(&1));
    let first_dash2 = freeze_frames.iter().position(|&f| f == 1).unwrap();
    assert!(
        freeze_frames[first_dash2..].iter().all(|&f| f == 1),
        "DashFreeze must hold dash2 (frame 1) until dash launches: {freeze_frames:?}"
    );

    // Dash must hold frame 0 (crouch.png) across its entire flight
    assert!(!dash_frames.is_empty());
    assert!(
        dash_frames.iter().all(|&f| f == 0),
        "Dash must hold crouch.png frame 0 throughout flight: {dash_frames:?}"
    );
}
