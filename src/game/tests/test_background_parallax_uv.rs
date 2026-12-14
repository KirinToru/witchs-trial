use glam::Vec2;
use crate::engine::WORLD_VIEWPORT_SIZE;
use crate::game::render::{BG_PARALLAX_FACTOR, BG_TILE_SIZE, compute_bg_uv};

//------------[Verify Repeating Background Parallax UV Offset, Wrapping, and Constant Tile Scale]-------------------
#[test]
fn test_background_parallax_uv() {
    let eps = 1e-5;
    let vp = WORLD_VIEWPORT_SIZE; // 512x288
    let expected_span = vp / BG_TILE_SIZE;

    // 1. At origin (0, 0), UV starts at (0, 0) and spans viewport_size / tile_size
    let (min0, max0) = compute_bg_uv(Vec2::ZERO, vp, BG_TILE_SIZE, BG_PARALLAX_FACTOR);
    assert!((min0 - Vec2::ZERO).length() < eps);
    assert!(((max0 - min0) - expected_span).length() < eps);

    // 2. Smooth proportional UV shift with parallax factor without wrapping yet
    let cam = Vec2::new(64.0, 32.0);
    let (min1, max1) = compute_bg_uv(cam, vp, BG_TILE_SIZE, BG_PARALLAX_FACTOR);
    let expected_min1 = (cam * BG_PARALLAX_FACTOR) / BG_TILE_SIZE;
    assert!((min1 - expected_min1).length() < eps);
    assert!(((max1 - min1) - expected_span).length() < eps);

    // 3. Large positive and negative camera coordinates wrap uv_min cleanly into [0, 1)
    for test_cam in [Vec2::new(10_000.0, 5_555.0), Vec2::new(-120.0, -45.0)] {
        let (min_w, max_w) = compute_bg_uv(test_cam, vp, BG_TILE_SIZE, BG_PARALLAX_FACTOR);
        assert!(min_w.x >= 0.0 && min_w.x < 1.0, "uv_min.x out of [0,1): {}", min_w.x);
        assert!(min_w.y >= 0.0 && min_w.y < 1.0, "uv_min.y out of [0,1): {}", min_w.y);
        assert!(((max_w - min_w) - expected_span).length() < eps);
    }

    // 4. Setting parallax to 0.0 keeps background static regardless of camera position
    let (min_static, max_static) = compute_bg_uv(Vec2::new(500.0, 200.0), vp, BG_TILE_SIZE, 0.0);
    assert!((min_static - Vec2::ZERO).length() < eps);
    assert!(((max_static - min_static) - expected_span).length() < eps);
}
