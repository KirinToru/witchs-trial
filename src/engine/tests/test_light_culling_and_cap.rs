use glam::Vec2;
use crate::engine::renderer::{MAX_LIGHTS, PointLight, WORLD_VIEWPORT_SIZE, select_visible_lights};

//------------[Verify off-screen light culling and MAX_LIGHTS cap keeping player light priority]-------------------
#[test]
fn test_light_culling_and_cap() {
    let cam_pos = Vec2::new(100.0, 100.0);
    let vp = WORLD_VIEWPORT_SIZE; // 512x288 -> visible [100..612, 100..388]

    // 1. Player light near left edge plus off-screen and radius-touching map lights
    let player_light = PointLight {
        pos: Vec2::new(120.0, 244.0),
        radius: 64.0,
        intensity: 0.65,
        color: [0.88, 0.90, 1.0],
    };
    let offscreen_far = PointLight {
        pos: Vec2::new(900.0, 200.0),
        radius: 100.0, // reaches x = 800, strictly outside x = 612
        intensity: 1.0,
        color: [1.0, 0.8, 0.5],
    };
    let edge_touching = PointLight {
        pos: Vec2::new(660.0, 200.0),
        radius: 80.0, // reaches x = 580, overlaps right edge of camera
        intensity: 1.0,
        color: [1.0, 0.8, 0.5],
    };
    let zero_intensity = PointLight {
        pos: Vec2::new(300.0, 200.0),
        radius: 100.0,
        intensity: 0.0,
        color: [1.0, 1.0, 1.0],
    };

    let filtered = select_visible_lights(
        cam_pos,
        vp,
        &[player_light, offscreen_far, edge_touching, zero_intensity],
        MAX_LIGHTS,
    );
    assert_eq!(filtered.len(), 2);
    assert_eq!(filtered[0], player_light);
    assert_eq!(filtered[1], edge_touching);

    // 2. Dense map with 50 visible lights must cap to MAX_LIGHTS and preserve player light at slot 0
    let mut dense = Vec::with_capacity(51);
    dense.push(player_light);
    for i in 0..50 {
        dense.push(PointLight {
            pos: Vec2::new(356.0 + (i as f32 - 25.0) * 6.0, 244.0),
            radius: 120.0,
            intensity: 1.0,
            color: [1.0, 0.78, 0.48],
        });
    }

    let capped = select_visible_lights(cam_pos, vp, &dense, MAX_LIGHTS);
    assert_eq!(capped.len(), MAX_LIGHTS);
    assert_eq!(capped[0], player_light);

    // Remaining lights must be ordered closest to camera center (356, 244)
    let cam_center = cam_pos + vp * 0.5;
    let first_map_dist = capped[1].pos.distance(cam_center);
    let last_map_dist = capped[MAX_LIGHTS - 1].pos.distance(cam_center);
    assert!(first_map_dist <= last_map_dist);
}
