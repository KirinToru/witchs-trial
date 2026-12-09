use crate::engine::assets;
use crate::player::sprites::{AnimTimings, SPRITE_CELL_SIZE, analyze_strip_rgba};
use crate::player::PlayerState;

//------------[Verify anim.cfg Parsing, Clamping, Fallback Repeat, and Automatic RGBA Strip Analysis]-------------------
#[test]
fn test_anim_cfg_parsing_and_strip_auto_frames() {
    let eps = 1e-6;

    // 1. Parse anim.cfg with comments, comma lists, clamping, invalid entries, aliases, and unknown keys
    let sample_cfg = r#"
        # Leading comment
        idle = 2.10, 0.20   # inline comment
        run = 0.048
        crouch = 0.08
        slide = 0.18
        dash_freeze = 0.001, 25.0, -3.0, bad, NaN
        walk = -1.0, nope
        unknown_key = 0.5
        push = 0.14, 0.16
    "#;
    let parsed = AnimTimings::parse_from_str(sample_cfg);

    assert!((parsed.frame_duration(PlayerState::Idle, 0) - 2.10).abs() < eps);
    assert!((parsed.frame_duration(PlayerState::Idle, 1) - 0.20).abs() < eps);
    assert!((parsed.frame_duration(PlayerState::JumpPrep, 0) - 0.08).abs() < eps);
    assert!((parsed.frame_duration(PlayerState::WallSlide, 0) - 0.18).abs() < eps);
    // Legacy key aliases (jumpprep / wallslide) still map cleanly to JumpPrep / WallSlide
    let alias_parsed = AnimTimings::parse_from_str("jumpprep=0.09\nwallslide=0.22\n");
    assert!((alias_parsed.frame_duration(PlayerState::JumpPrep, 0) - 0.09).abs() < eps);
    assert!((alias_parsed.frame_duration(PlayerState::WallSlide, 0) - 0.22).abs() < eps);
    // Single-value run repeats cleanly across 7+ frames
    for frame in 0..10 {
        assert!((parsed.frame_duration(PlayerState::Run, frame) - 0.048).abs() < eps);
    }
    // Clamped to 0.01..=10.0 while filtering negative, NaN, and text tokens
    assert!((parsed.frame_duration(PlayerState::DashFreeze, 0) - 0.01).abs() < eps);
    assert!((parsed.frame_duration(PlayerState::DashFreeze, 1) - 10.0).abs() < eps);
    // Frame index beyond configured list repeats last valid entry
    assert!((parsed.frame_duration(PlayerState::Push, 0) - 0.14).abs() < eps);
    assert!((parsed.frame_duration(PlayerState::Push, 1) - 0.16).abs() < eps);
    assert!((parsed.frame_duration(PlayerState::Push, 5) - 0.16).abs() < eps);
    // Fully invalid walk line preserves safe default (0.11s)
    assert!((parsed.frame_duration(PlayerState::Walk, 0) - 0.11).abs() < eps);

    // 2. Verify bundled assets/player/witch/anim.cfg parses to expected defaults
    let bundled_cfg = assets::load_string("assets/player/witch/anim.cfg")
        .expect("bundled witch/anim.cfg must load");
    let bundled_timings = AnimTimings::parse_from_str(&bundled_cfg);
    assert_eq!(bundled_timings, AnimTimings::default());

    // 3. Verify analyze_strip_rgba auto-detects frame counts, rows, and exact alpha bounds
    let width = 7 * SPRITE_CELL_SIZE; // 252 px -> 7 frames
    let height = 2 * SPRITE_CELL_SIZE; // 72 px -> right + left rows
    let mut rgba = vec![0u8; (width * height * 4) as usize];

    // Paint an opaque rectangle inside frame 3 row 0: x in 5..=24, y in 2..=34
    let f3_x = 3 * SPRITE_CELL_SIZE;
    for y in 2..=34 {
        for x in 5..=24 {
            let idx = ((y * width + (f3_x + x)) * 4) as usize;
            rgba[idx + 3] = 255;
        }
    }
    // Paint an opaque pixel inside frame 6 row 1: x = 10, y = 30
    let f6_x = 6 * SPRITE_CELL_SIZE;
    let left_y = SPRITE_CELL_SIZE + 30;
    let idx_l = ((left_y * width + (f6_x + 10)) * 4) as usize;
    rgba[idx_l + 3] = 255;

    let meta = analyze_strip_rgba(&rgba, width, height, SPRITE_CELL_SIZE);
    assert_eq!(meta.frame_count, 7);
    assert!(meta.has_left_row);
    assert_eq!(meta.right_bounds.len(), 7);
    assert_eq!(meta.left_bounds.len(), 7);

    // Frame 3 row 0 bounds match painted rectangle; frame 3 row 1 is empty
    assert!(!meta.right_bounds[3].empty);
    assert_eq!(meta.right_bounds[3].min_x, 5);
    assert_eq!(meta.right_bounds[3].max_x, 24);
    assert_eq!(meta.right_bounds[3].max_y, 34);
    assert!(meta.left_bounds[3].empty);

    // Frame 6 row 1 bounds match single painted pixel; frame 0 row 0 is empty
    assert!(meta.right_bounds[0].empty);
    assert!(!meta.left_bounds[6].empty);
    assert_eq!(meta.left_bounds[6].min_x, 10);
    assert_eq!(meta.left_bounds[6].max_x, 10);
    assert_eq!(meta.left_bounds[6].max_y, 30);
}
