use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::InputState;
use crate::physics::{PushableBox, AABB};
use crate::player::{Player, PlayerForm, PlayerState, RUN_ANIM_SPEED_THRESHOLD};

//------------[Verify Walk, Run, and Crate Push Animation State Transitions]-------------------
#[test]
fn test_walk_run_and_push_animation_states() {
    let floor_y = 200.0;
    let floor = vec![AABB::from_pos_size(
        Vec2::new(0.0, floor_y),
        Vec2::new(1000.0, 32.0),
    )];
    let dt = 1.0 / 60.0;

    // Part 1: Verify Idle -> Walk (< 180.0 px/s) -> Run (>= 180.0 px/s)
    let mut player = Player::new_headless(Vec2::new(50.0, floor_y - 26.0));
    player.grounded = true;

    let idle_input = InputState::new();
    player.update(
        dt,
        &idle_input,
        &floor,
        &[],
        &[],
        &[],
        &[],
        &mut [],
        &mut [],
    );
    assert_eq!(player.state, PlayerState::Idle);

    let mut run_input = InputState::new();
    run_input.on_key_event(PhysicalKey::Code(KeyCode::KeyD), ElementState::Pressed);

    // Verify default Run timing matches anim.cfg (0.048s per frame)
    assert!((player.default_timings.frame_duration(PlayerState::Run, 0) - 0.048).abs() < 1e-6);

    let mut saw_walk = false;
    let mut saw_run_frames = [false; 6];
    let mut wrapped_to_zero = false;
    let mut prev_run_frame = None;
    for _ in 0..35 {
        player.update(
            dt,
            &run_input,
            &floor,
            &[],
            &[],
            &[],
            &[],
            &mut [],
            &mut [],
        );
        assert!(player.grounded);
        if player.vel.x.abs() > 10.0 && player.vel.x.abs() < RUN_ANIM_SPEED_THRESHOLD {
            assert_eq!(player.state, PlayerState::Walk);
            saw_walk = true;
        } else if player.vel.x.abs() >= RUN_ANIM_SPEED_THRESHOLD {
            assert_eq!(player.state, PlayerState::Run);
            saw_run_frames[player.anim_frame] = true;
            if prev_run_frame == Some(5) && player.anim_frame == 0 {
                wrapped_to_zero = true;
            }
            prev_run_frame = Some(player.anim_frame);
        }
        run_input.clear_frame_edges();
    }
    assert!(saw_walk, "player never entered Walk below threshold");
    assert!(
        saw_run_frames.iter().all(|&seen| seen),
        "player did not cycle through all 6 Run frames (run1..run6): {saw_run_frames:?}"
    );
    assert!(wrapped_to_zero, "6-frame Run cycle did not wrap cleanly from frame 5 back to 0");

    // Part 2: Verify Push state when pushing a crate in both Witch and Beast forms
    for form in [PlayerForm::Witch, PlayerForm::Beast] {
        let mut pusher = Player::new_headless(Vec2::new(100.0, floor_y - 26.0));
        pusher.grounded = true;
        pusher.form = form;

        let mut crates = vec![PushableBox::new(Vec2::new(
            pusher.pos.x + pusher.size.x,
            floor_y - 32.0,
        ))];
        crates[0].grounded = true;

        let mut push_input = InputState::new();
        push_input.on_key_event(PhysicalKey::Code(KeyCode::KeyD), ElementState::Pressed);

        let mut saw_push = false;
        for _ in 0..5 {
            pusher.update(
                dt,
                &push_input,
                &floor,
                &[],
                &[],
                &[],
                &[],
                &mut crates,
                &mut [],
            );
            crates[0].update_step(dt, &floor, &[], &[], &[], &[], &[], 400.0);
            if pusher.is_pushing_crate {
                assert_eq!(pusher.state, PlayerState::Push);
                saw_push = true;
            }
            push_input.clear_frame_edges();
        }
        assert!(saw_push, "player did not enter Push state for {form:?}");
    }
}
