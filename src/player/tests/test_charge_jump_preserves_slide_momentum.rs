use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::InputState;
use crate::physics::AABB;
use crate::player::{
    JUMP_CHARGE_GROUND_FRICTION, JUMP_CHARGE_ICE_FRICTION, Player, PlayerState,
};

//------------[Verify Grounded Charge Jump Slides Smoothly, Preserves Slide and Bhop Momentum, and Slides Longer on Ice]-------------------
#[test]
fn test_charge_jump_preserves_slide_momentum() {
    let floor_y = 200.0;
    let floor = vec![AABB::from_pos_size(
        Vec2::new(0.0, floor_y),
        Vec2::new(1200.0, 32.0),
    )];
    let dt = 1.0 / 60.0;
    let eps = 1e-2;

    // 1. Entering crouch charge while running does NOT zero velocity immediately;
    //    it decelerates by JUMP_CHARGE_GROUND_FRICTION per tick while staying in JumpPrep
    let mut ground_player = Player::new_headless(Vec2::new(100.0, floor_y - 26.0));
    ground_player.grounded = true;
    ground_player.vel.x = 250.0;

    let mut input = InputState::new();
    input.on_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Pressed);
    ground_player.update(dt, &input, &floor, &[], &[], &[], &[], &mut [], &mut []);

    let expected_after_1 = 250.0 - JUMP_CHARGE_GROUND_FRICTION * dt;
    assert!(ground_player.is_charging_jump);
    assert_eq!(ground_player.state, PlayerState::JumpPrep);
    assert!(
        (ground_player.vel.x - expected_after_1).abs() < eps,
        "First ground charge tick expected {}, got {}",
        expected_after_1,
        ground_player.vel.x
    );
    assert!(ground_player.pos.x > 100.0);

    // Hold Space for 3 more ticks (also aiming with D on one tick must not accelerate)
    input.clear_frame_edges();
    for tick in 0..3 {
        if tick == 1 {
            input.on_key_event(PhysicalKey::Code(KeyCode::KeyD), ElementState::Pressed);
        }
        ground_player.update(dt, &input, &floor, &[], &[], &[], &[], &mut [], &mut []);
        assert_eq!(ground_player.state, PlayerState::JumpPrep);
        if tick == 1 {
            input.on_key_event(PhysicalKey::Code(KeyCode::KeyD), ElementState::Released);
        }
    }
    let expected_after_4 = 250.0 - 4.0 * JUMP_CHARGE_GROUND_FRICTION * dt;
    assert!(
        (ground_player.vel.x - expected_after_4).abs() < eps,
        "After 4 ground charge ticks expected {}, got {}",
        expected_after_4,
        ground_player.vel.x
    );

    // 2. Releasing Space without holding A/D keeps remaining positive slide velocity in air
    input.on_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Released);
    ground_player.update(dt, &input, &floor, &[], &[], &[], &[], &mut [], &mut []);
    assert!(!ground_player.is_charging_jump);
    assert!(!ground_player.grounded);
    assert!(ground_player.vel.y < 0.0);
    assert!(
        (ground_player.vel.x - expected_after_4).abs() < eps,
        "Release without directional input must preserve slide vel.x {}, got {}",
        expected_after_4,
        ground_player.vel.x
    );

    // Next airborne tick without input preserves slide momentum without cutting it
    input.clear_frame_edges();
    ground_player.update(dt, &input, &floor, &[], &[], &[], &[], &mut [], &mut []);
    assert!((ground_player.vel.x - expected_after_4).abs() < eps);

    // 3. Ice crouch slide loses velocity much slower than normal ground
    let mut normal_cmp = Player::new_headless(Vec2::new(100.0, floor_y - 26.0));
    normal_cmp.grounded = true;
    normal_cmp.vel.x = 250.0;

    let mut ice_cmp = Player::new_headless(Vec2::new(100.0, floor_y - 26.0));
    ice_cmp.grounded = true;
    ice_cmp.vel.x = 250.0;

    let mut hold_space = InputState::new();
    hold_space.on_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Pressed);
    for tick in 0..6 {
        if tick > 0 {
            hold_space.clear_frame_edges();
        }
        normal_cmp.update(dt, &hold_space, &floor, &[], &[], &[], &[], &mut [], &mut []);
        ice_cmp.update(
            dt,
            &hold_space,
            &floor,
            &[],
            &[],
            &[],
            &floor,
            &mut [],
            &mut [],
        );
        assert_eq!(normal_cmp.state, PlayerState::JumpPrep);
        assert_eq!(ice_cmp.state, PlayerState::JumpPrep);
    }

    let expected_normal_6 = 250.0 - 6.0 * JUMP_CHARGE_GROUND_FRICTION * dt;
    let expected_ice_6 = 250.0 - 6.0 * JUMP_CHARGE_ICE_FRICTION * dt;
    assert!((normal_cmp.vel.x - expected_normal_6).abs() < eps);
    assert!((ice_cmp.vel.x - expected_ice_6).abs() < eps);
    assert!(
        ice_cmp.vel.x > normal_cmp.vel.x + 50.0,
        "Ice slide speed ({}) must remain significantly higher than ground slide ({})",
        ice_cmp.vel.x,
        normal_cmp.vel.x
    );

    // 4. Launching within active bhop window preserves faster-than-run momentum in air
    let mut bhop_player = Player::new_headless(Vec2::new(100.0, floor_y - 26.0));
    bhop_player.grounded = true;
    bhop_player.vel.x = 300.0;
    bhop_player.is_bhopping = true;
    bhop_player.bhop_velocity = 300.0;
    bhop_player.bhop_timer = 0.25;

    let mut bhop_input = InputState::new();
    bhop_input.on_key_event(PhysicalKey::Code(KeyCode::KeyD), ElementState::Pressed);
    bhop_input.on_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Pressed);
    bhop_player.update(dt, &bhop_input, &floor, &[], &[], &[], &[], &mut [], &mut []);
    assert!(bhop_player.vel.x > 280.0);

    bhop_input.clear_frame_edges();
    bhop_input.on_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Released);
    bhop_player.update(dt, &bhop_input, &floor, &[], &[], &[], &[], &mut [], &mut []);
    let launched_vx = bhop_player.vel.x;
    assert!(
        launched_vx > 280.0,
        "Same-direction launch during bhop must keep speed above 250 run speed, got {}",
        launched_vx
    );
    assert!(bhop_player.is_bhopping);

    // Next airborne tick holding D must not clamp bhop speed down to 250 px/s
    bhop_player.update(dt, &bhop_input, &floor, &[], &[], &[], &[], &mut [], &mut []);
    assert!(
        bhop_player.vel.x >= launched_vx,
        "Airborne bhop momentum must not be cut on launch follow-up, got {}",
        bhop_player.vel.x
    );
}
