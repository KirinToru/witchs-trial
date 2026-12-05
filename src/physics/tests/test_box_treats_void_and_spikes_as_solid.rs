use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::InputState;
use crate::physics::{PushableBox, AABB, BOX_SIZE};
use crate::player::Player;

//------------[Verify PushableBox Treats Void and Spike Colliders as Solid Blocks]-------------------
#[test]
fn test_box_treats_void_and_spikes_as_solid() {
    let eps = 1e-4;
    let dt = 1.0 / 60.0;

    // 1. Falling onto Void stops flush on top edge and keeps active == true
    let void_tiles = vec![AABB::from_pos_size(
        Vec2::new(80.0, 160.0),
        Vec2::new(64.0, 32.0),
    )];
    let mut void_drop = PushableBox::new(Vec2::new(96.0, 100.0));
    for _ in 0..20 {
        void_drop.update_step(dt, &[], &[], &[], &void_tiles, &[], &[], 500.0);
    }
    assert!(void_drop.active);
    assert!(void_drop.grounded);
    assert_eq!(void_drop.vel.y, 0.0);
    assert!((void_drop.pos.y - (160.0 - BOX_SIZE)).abs() < eps);

    // 2. Falling onto Spike stops flush on top edge and keeps active == true
    let spike_tiles = vec![AABB::from_pos_size(
        Vec2::new(80.0, 160.0),
        Vec2::new(64.0, 32.0),
    )];
    let mut spike_drop = PushableBox::new(Vec2::new(96.0, 100.0));
    for _ in 0..20 {
        spike_drop.update_step(dt, &[], &[], &[], &[], &spike_tiles, &[], 500.0);
    }
    assert!(spike_drop.active);
    assert!(spike_drop.grounded);
    assert_eq!(spike_drop.vel.y, 0.0);
    assert!((spike_drop.pos.y - (160.0 - BOX_SIZE)).abs() < eps);

    // 3. Sliding and pushing horizontally against Void and Spike stops flush at side wall
    let floor_y = 200.0;
    let floor = vec![AABB::from_pos_size(
        Vec2::new(0.0, floor_y),
        Vec2::new(400.0, 32.0),
    )];
    let wall_void = vec![AABB::from_pos_size(
        Vec2::new(180.0, floor_y - 32.0),
        Vec2::new(32.0, 32.0),
    )];
    let wall_spike = vec![AABB::from_pos_size(
        Vec2::new(180.0, floor_y - 32.0),
        Vec2::new(32.0, 32.0),
    )];

    let mut slide_void = PushableBox::new(Vec2::new(100.0, floor_y - BOX_SIZE));
    slide_void.grounded = true;
    slide_void.vel.x = 500.0;
    for _ in 0..20 {
        slide_void.update_step(dt, &floor, &[], &[], &wall_void, &[], &[], 500.0);
    }
    assert!(slide_void.active);
    assert_eq!(slide_void.vel.x, 0.0);
    assert!((slide_void.pos.x + BOX_SIZE - 180.0).abs() < eps);

    let mut push_crates = vec![PushableBox::new(Vec2::new(148.0, floor_y - BOX_SIZE))];
    push_crates[0].grounded = true;
    let mut player = Player::new_headless(Vec2::new(148.0 - 18.0, floor_y - 26.0));
    player.grounded = true;
    let mut right = InputState::new();
    right.on_key_event(PhysicalKey::Code(KeyCode::KeyD), ElementState::Pressed);

    for _ in 0..10 {
        PushableBox::update_all(&mut push_crates, dt, &floor, &[], &[], &[], &wall_spike, 500.0);
        player.update(
            dt,
            &right,
            &floor,
            &[],
            &[],
            &wall_spike,
            &[],
            &mut push_crates,
            &mut [],
        );
        right.clear_frame_edges();
    }
    assert!(push_crates[0].active);
    assert_eq!(push_crates[0].vel.x, 0.0);
    assert!((push_crates[0].pos.x + BOX_SIZE - 180.0).abs() < eps);

    // 4. Reset restores initial spawn position and bottom-pit fallback still resets cleanly
    push_crates[0].pos.y = 600.0;
    push_crates[0].update_step(dt, &[], &[], &[], &[], &[], &[], 500.0);
    assert!(!push_crates[0].active);
    push_crates[0].reset();
    assert!(push_crates[0].active);
    assert_eq!(push_crates[0].pos, Vec2::new(148.0, floor_y - BOX_SIZE));
    assert_eq!(push_crates[0].vel, Vec2::ZERO);
}
