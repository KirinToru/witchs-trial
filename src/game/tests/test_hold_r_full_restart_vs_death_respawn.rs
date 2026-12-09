use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::InputState;
use crate::game::Game;
use crate::map::{InteractiveKind, InteractiveTile, TmxMap};
use crate::physics::AABB;
use crate::player::PlayerForm;

//------------[Verify Hold-R Performs Full Level Restart While Death Respawns at Checkpoint]-------------------
#[test]
fn test_hold_r_full_restart_vs_death_respawn() {
    let floor_y = 200.0;
    let spawn_pos = Vec2::new(40.0, floor_y - 26.0);
    let moon_pos = Vec2::new(100.0, floor_y - 32.0);
    let cp_pos = Vec2::new(220.0, floor_y - 32.0);
    let crate_spawn = Vec2::new(320.0, floor_y - 32.0);

    let map = TmxMap::new_headless(
        20,
        12,
        32.0,
        spawn_pos,
        vec![AABB::from_pos_size(Vec2::new(0.0, floor_y), Vec2::new(640.0, 32.0))],
        vec![crate_spawn],
        vec![
            InteractiveTile {
                pos: moon_pos,
                size: Vec2::splat(32.0),
                kind: InteractiveKind::Moon,
                activated: false,
            },
            InteractiveTile {
                pos: cp_pos,
                size: Vec2::splat(32.0),
                kind: InteractiveKind::Checkpoint,
                activated: false,
            },
        ],
    );

    let mut game = Game::new_headless(map);
    let dt = 1.0 / 60.0;
    let empty_input = InputState::new();

    // 1. Collect Moon, advance stats, move crate, and activate checkpoint with W
    game.player.pos = Vec2::new(moon_pos.x + 4.0, floor_y - 26.0);
    game.player.grounded = true;
    game.update(dt, &empty_input);
    assert_eq!(game.player.form, PlayerForm::Beast);
    assert!(game.map.interactives[0].activated);

    game.crates[0].pos.x = 380.0;
    game.crates[0].prev_pos.x = 380.0;
    game.player.jumps_count = 4;
    game.player.dashes_count = 2;
    game.player.pos = cp_pos;
    game.player.prev_pos = cp_pos;

    let mut interact_input = InputState::new();
    interact_input.on_key_event(PhysicalKey::Code(KeyCode::KeyW), ElementState::Pressed);
    game.update(dt, &interact_input);
    assert_eq!(game.player.checkpoint_pos, cp_pos);
    assert_eq!(game.player.checkpoint_form, PlayerForm::Beast);
    assert!(game.map.interactives[1].activated);

    // 2. Dying must respawn at the checkpoint while preserving run counters
    game.player.dead = true;
    for _ in 0..30 {
        game.update(dt, &empty_input);
        if !game.player.dead {
            break;
        }
    }
    assert!(!game.player.dead);
    assert_eq!(game.player.pos, cp_pos);
    assert_eq!(game.player.form, PlayerForm::Beast);
    assert_eq!(game.deaths_count, 1);
    assert_eq!(game.player.jumps_count, 4);
    assert_eq!(game.player.dashes_count, 2);
    assert!(game.level_time > 0.0);

    // Let death fade clear before holding R
    for _ in 0..30 {
        game.update(dt, &empty_input);
    }

    // 3. Holding R (Key::Reset) until fade reaches 1.0 must run a full level restart
    let mut reset_input = InputState::new();
    reset_input.on_key_event(PhysicalKey::Code(KeyCode::KeyR), ElementState::Pressed);
    for _ in 0..30 {
        game.update(dt, &reset_input);
    }

    assert!(game.r_hold_reset_done);
    assert_eq!(game.player.pos, spawn_pos);
    assert_eq!(game.player.checkpoint_pos, spawn_pos);
    assert_eq!(game.player.form, PlayerForm::Witch);
    assert_eq!(game.player.checkpoint_form, PlayerForm::Witch);
    assert_eq!(game.deaths_count, 0);
    assert_eq!(game.player.jumps_count, 0);
    assert_eq!(game.player.dashes_count, 0);
    assert_eq!(game.level_time, 0.0);
    assert!(!game.map.interactives[0].activated);
    assert!(!game.map.interactives[1].activated);
    assert!((game.crates[0].pos.x - crate_spawn.x).abs() < 1e-4);
}
