use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::{InputState, SfxEvent};
use crate::physics::AABB;
use crate::player::{
    BEAST_JUMP_MULT, JUMP_CHARGE_GROUND_FRICTION, JUMP_CHARGE_MAX_TIME, JUMP_CHARGE_MIN_RATIO,
    Player, PlayerForm, PlayerState,
};

//------------[Simulate full jump trajectory and return (launch_vel_y, apex_height)]-------------------
fn measure_charged_jump(
    form: PlayerForm,
    hold_duration: f32,
    hold_right_on_release: bool,
) -> (f32, f32, f32) {
    let floor_y = 200.0;
    let floor = vec![AABB::from_pos_size(
        Vec2::new(0.0, floor_y),
        Vec2::new(800.0, 32.0),
    )];
    let dt = 1.0 / 60.0;

    let mut player = Player::new_headless(Vec2::new(100.0, floor_y - 26.0));
    player.form = form;
    player.grounded = true;
    player.vel.x = 200.0;
    let start_y = player.pos.y;

    // 1. Press Space to enter grounded JumpPrep charge -> decelerates smoothly without instant stop
    let mut input = InputState::new();
    input.on_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Pressed);
    player.update(dt, &input, &floor, &[], &[], &[], &[], &mut [], &mut []);
    assert!(player.is_charging_jump);
    assert!(
        (player.vel.x - (200.0 - JUMP_CHARGE_GROUND_FRICTION * dt)).abs() < 1e-3,
        "First charge tick should decelerate by JUMP_CHARGE_GROUND_FRICTION * dt, got {}",
        player.vel.x
    );
    assert_eq!(player.state, PlayerState::JumpPrep);
    assert_eq!(player.jumps_count, 0);

    // 2. Hold Space for requested charge duration while aiming left then releasing aim
    input.clear_frame_edges();
    let hold_ticks = (hold_duration / dt).round() as usize;
    let mut prev_vx = player.vel.x;
    for tick in 0..hold_ticks {
        if tick == 0 {
            input.on_key_event(PhysicalKey::Code(KeyCode::KeyA), ElementState::Pressed);
        }
        player.update(dt, &input, &floor, &[], &[], &[], &[], &mut [], &mut []);
        assert!(player.is_charging_jump);
        assert!(
            player.vel.x <= prev_vx + 1e-4 && player.vel.x >= 0.0,
            "Crouch slide velocity must decelerate monotonically without ground acceleration"
        );
        prev_vx = player.vel.x;
        assert_eq!(player.state, PlayerState::JumpPrep);
        if tick == 0 {
            assert_eq!(player.facing, -1.0);
            input.on_key_event(PhysicalKey::Code(KeyCode::KeyA), ElementState::Released);
        }
    }

    // 3. Release Space to launch (optionally holding D for directional boost)
    input.on_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Released);
    if hold_right_on_release {
        input.on_key_event(PhysicalKey::Code(KeyCode::KeyD), ElementState::Pressed);
    }
    player.update(dt, &input, &floor, &[], &[], &[], &[], &mut [], &mut []);

    assert!(!player.is_charging_jump);
    assert_eq!(player.jumps_count, 1);
    assert!(player.pending_sfx.contains(&SfxEvent::Jump));
    let launch_vel_y = player.vel.y - 1200.0 * dt;
    let launch_vel_x = player.vel.x;

    // 4. Track peak apex height during flight without releasing/re-pressing Space
    let mut min_y = player.pos.y;
    for _ in 0..120 {
        player.update(dt, &input, &floor, &[], &[], &[], &[], &mut [], &mut []);
        if player.pos.y < min_y {
            min_y = player.pos.y;
        }
        if player.grounded {
            break;
        }
    }

    (launch_vel_y, start_y - min_y, launch_vel_x)
}

//------------[Verify Grounded Charge Jump Stops Player in JumpPrep, Scales Height, and Caps at Max Impulse]-------------------
#[test]
fn test_charge_jump_duration_scales_height() {
    let eps = 1e-3;

    // 1. Short tap vs full charge vs over-charge in Witch form
    let (short_vy, short_h, short_vx) = measure_charged_jump(PlayerForm::Witch, 0.0, false);
    let (full_vy, full_h, full_vx) =
        measure_charged_jump(PlayerForm::Witch, JUMP_CHARGE_MAX_TIME, true);
    let (over_vy, over_h, over_vx) =
        measure_charged_jump(PlayerForm::Witch, JUMP_CHARGE_MAX_TIME * 3.0, false);

    assert!(
        (short_vy - (-520.0 * JUMP_CHARGE_MIN_RATIO)).abs() < eps,
        "Short tap should launch at JUMP_CHARGE_MIN_RATIO (-286.0), got {}",
        short_vy
    );
    assert!(
        (full_vy - (-520.0)).abs() < eps,
        "Full charge should hit exact previous max jump velocity (-520.0), got {}",
        full_vy
    );
    assert!(
        (over_vy - full_vy).abs() < eps && (over_h - full_h).abs() < eps,
        "Holding past JUMP_CHARGE_MAX_TIME must not exceed max velocity or height"
    );
    assert!(
        full_h > short_h * 2.5,
        "Full charged jump ({} px) must be significantly higher than short tap ({} px)",
        full_h,
        short_h
    );
    assert!(
        short_vx > 180.0 && short_vx < 200.0,
        "Short tap while running should keep most horizontal slide momentum, got {}",
        short_vx
    );
    assert_eq!(full_vx, 250.0);
    assert_eq!(over_vx, 0.0);

    // 2. Full charge in Beast form hits exact Beast max impulse (-520 * 1.25 = -650)
    let (beast_vy, _, _) = measure_charged_jump(PlayerForm::Beast, JUMP_CHARGE_MAX_TIME, false);
    assert!(
        (beast_vy - (-520.0 * BEAST_JUMP_MULT)).abs() < eps,
        "Full Beast charge should launch at -650.0, got {}",
        beast_vy
    );

    // 3. Pressing Dash while charging cancels crouch charge and starts DashFreeze
    let floor_y = 200.0;
    let floor = vec![AABB::from_pos_size(
        Vec2::new(0.0, floor_y),
        Vec2::new(400.0, 32.0),
    )];
    let dt = 1.0 / 60.0;
    let mut dash_cancel = Player::new_headless(Vec2::new(100.0, floor_y - 26.0));
    dash_cancel.grounded = true;
    let mut input = InputState::new();
    input.on_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Pressed);
    dash_cancel.update(dt, &input, &floor, &[], &[], &[], &[], &mut [], &mut []);
    assert!(dash_cancel.is_charging_jump);

    input.clear_frame_edges();
    input.on_key_event(PhysicalKey::Code(KeyCode::ShiftLeft), ElementState::Pressed);
    dash_cancel.update(dt, &input, &floor, &[], &[], &[], &[], &mut [], &mut []);
    assert!(!dash_cancel.is_charging_jump);
    assert_eq!(dash_cancel.state, PlayerState::DashFreeze);

    // 4. Holding S + Space on a one-way platform drops through instead of charging
    let one_way = vec![AABB::from_pos_size(
        Vec2::new(0.0, 120.0),
        Vec2::new(300.0, 32.0),
    )];
    let mut dropper = Player::new_headless(Vec2::new(100.0, 120.0 - 26.0));
    dropper.grounded = true;
    let mut drop_input = InputState::new();
    drop_input.on_key_event(PhysicalKey::Code(KeyCode::KeyS), ElementState::Pressed);
    drop_input.on_key_event(PhysicalKey::Code(KeyCode::Space), ElementState::Pressed);
    dropper.update(dt, &drop_input, &[], &one_way, &[], &[], &[], &mut [], &mut []);
    assert!(!dropper.is_charging_jump);
    assert!(!dropper.grounded);
    assert!(dropper.vel.y > 0.0);
}
