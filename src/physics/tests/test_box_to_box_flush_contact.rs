use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::InputState;
use crate::physics::{PushableBox, AABB, BOX_SIZE};
use crate::player::Player;

//------------[Verify Sliding and Chain-Pushed Crates Meet Flush With Zero Pixel Gap]-------------------
#[test]
fn test_box_to_box_flush_contact() {
    let floor_y = 200.0;
    let floor = vec![AABB::from_pos_size(
        Vec2::new(-200.0, floor_y),
        Vec2::new(1000.0, 32.0),
    )];
    let dt = 1.0 / 60.0;
    let eps = 1e-4;

    // 1. High-speed sliding crate A into stationary crate B moving right
    let mut crates_right = vec![
        PushableBox::new(Vec2::new(100.0, floor_y - BOX_SIZE)),
        PushableBox::new(Vec2::new(175.0, floor_y - BOX_SIZE)),
    ];
    crates_right[0].grounded = true;
    crates_right[1].grounded = true;
    crates_right[0].vel.x = 620.0;

    for _ in 0..30 {
        PushableBox::update_all(&mut crates_right, dt, &floor, &[], &[], &[], &[], 400.0);
    }
    let gap_right = crates_right[1].pos.x - (crates_right[0].pos.x + BOX_SIZE);
    assert!(
        gap_right.abs() < eps,
        "expected 0.0 px gap moving right, got {gap_right}"
    );
    assert_eq!(crates_right[0].vel.x, 0.0);

    // 2. High-speed sliding crate A into stationary crate B moving left
    let mut crates_left = vec![
        PushableBox::new(Vec2::new(200.0, floor_y - BOX_SIZE)),
        PushableBox::new(Vec2::new(125.0, floor_y - BOX_SIZE)),
    ];
    crates_left[0].grounded = true;
    crates_left[1].grounded = true;
    crates_left[0].vel.x = -620.0;

    for _ in 0..30 {
        PushableBox::update_all(&mut crates_left, dt, &floor, &[], &[], &[], &[], 400.0);
    }
    let gap_left = crates_left[0].pos.x - (crates_left[1].pos.x + BOX_SIZE);
    assert!(
        gap_left.abs() < eps,
        "expected 0.0 px gap moving left, got {gap_left}"
    );
    assert_eq!(crates_left[0].vel.x, 0.0);

    // 3. Player pushing crate A across a small gap (1.5 px) into wall-blocked crate B
    let wall = vec![
        AABB::from_pos_size(Vec2::new(-200.0, floor_y), Vec2::new(1000.0, 32.0)),
        AABB::from_pos_size(Vec2::new(200.0, floor_y - 64.0), Vec2::new(32.0, 64.0)),
    ];
    let mut push_crates = vec![
        PushableBox::new(Vec2::new(134.5, floor_y - BOX_SIZE)),
        PushableBox::new(Vec2::new(200.0 - BOX_SIZE, floor_y - BOX_SIZE)),
    ];
    push_crates[0].grounded = true;
    push_crates[1].grounded = true;

    let mut player = Player::new_headless(Vec2::new(134.5 - 18.0, floor_y - 26.0));
    player.grounded = true;

    let mut push_right = InputState::new();
    push_right.on_key_event(PhysicalKey::Code(KeyCode::KeyD), ElementState::Pressed);

    for _ in 0..20 {
        PushableBox::update_all(&mut push_crates, dt, &wall, &[], &[], &[], &[], 400.0);
        player.update(
            dt,
            &push_right,
            &wall,
            &[],
            &[],
            &[],
            &[],
            &mut push_crates,
            &mut [],
        );
        push_right.clear_frame_edges();
    }

    let final_push_gap = push_crates[1].pos.x - (push_crates[0].pos.x + BOX_SIZE);
    assert!(
        final_push_gap.abs() < eps,
        "expected pushed crate to sit flush against blocked crate with 0.0 px gap, got {final_push_gap}"
    );
    assert_eq!(push_crates[0].vel.x, 0.0);
}
