use glam::Vec2;
use crate::engine::{UI_VIEWPORT_SIZE, WORLD_VIEWPORT_SIZE};
use crate::game::compute_clamped_camera_target;

//------------[Verify 512x288 world camera tracking, clamping, and small-map centering]-------------------
#[test]
fn test_camera_viewport_clamping() {
    assert_eq!(WORLD_VIEWPORT_SIZE, Vec2::new(512.0, 288.0));
    assert_eq!(UI_VIEWPORT_SIZE, Vec2::new(640.0, 360.0));

    // Large map: camera centers player inside interior and clamps cleanly to map edges
    let large_map = Vec2::new(1600.0, 960.0);
    let mid_cam = compute_clamped_camera_target(Vec2::new(700.0, 500.0), WORLD_VIEWPORT_SIZE, large_map);
    assert_eq!(mid_cam, Vec2::new(700.0 - 256.0, 500.0 - 144.0));

    let top_left_cam = compute_clamped_camera_target(Vec2::new(40.0, 30.0), WORLD_VIEWPORT_SIZE, large_map);
    assert_eq!(top_left_cam, Vec2::ZERO);

    let bottom_right_cam =
        compute_clamped_camera_target(Vec2::new(1580.0, 940.0), WORLD_VIEWPORT_SIZE, large_map);
    assert_eq!(bottom_right_cam, large_map - WORLD_VIEWPORT_SIZE);

    // Exact 512x288 map stays anchored at origin
    let exact_cam =
        compute_clamped_camera_target(Vec2::new(300.0, 150.0), WORLD_VIEWPORT_SIZE, WORLD_VIEWPORT_SIZE);
    assert_eq!(exact_cam, Vec2::ZERO);

    // Map smaller than 512x288 centers safely on both axes without clamp panic
    let small_map = Vec2::new(320.0, 192.0);
    let small_cam =
        compute_clamped_camera_target(Vec2::new(160.0, 96.0), WORLD_VIEWPORT_SIZE, small_map);
    assert_eq!(small_cam, Vec2::new(-96.0, -48.0));
}
