use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::InputState;
use crate::game::Game;
use crate::map::{InteractiveKind, InteractiveTile, TmxMap};
use crate::physics::AABB;
use crate::player::PlayerForm;

//------------[Verify Checkpoint World Snapshot Keeps Collected Moon and Crate State Across Respawn]-------------------
#[test]
fn test_checkpoint_world_snapshot_moon_and_crates() {
    let floor_y = 200.0;
    let spawn_pos = Vec2::new(32.0, floor_y - 26.0);
    let moon_before_cp = Vec2::new(96.0, floor_y - 32.0);
    let cp_pos = Vec2::new(192.0, floor_y - 32.0);
    let moon_after_cp = Vec2::new(288.0, floor_y - 32.0);
    let crate_spawn = Vec2::new(384.0, floor_y - 32.0);

    let map = TmxMap::new_headless(
        20,
        12,
        32.0,
        spawn_pos,
        vec![AABB::from_pos_size(Vec2::new(0.0, floor_y), Vec2::new(640.0, 32.0))],
        vec![crate_spawn],
        vec![
            InteractiveTile {
                pos: moon_before_cp,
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
            InteractiveTile {
                pos: moon_after_cp,
                size: Vec2::splat(32.0),
                kind: InteractiveKind::Moon,
                activated: false,
            },
        ],
    );

    let mut game = Game::new_headless(map);
    let dt = 1.0 / 60.0;
    let empty_input = InputState::new();

    // 1. Collect first Moon -> player becomes Beast and first Moon disappears
    game.player.pos = Vec2::new(moon_before_cp.x + 4.0, floor_y - 26.0);
    game.player.grounded = true;
    game.update(dt, &empty_input);
    assert_eq!(game.player.form, PlayerForm::Beast);
    assert!(game.map.interactives[0].activated);

    // 2. Move crate to a new spot and save checkpoint with W
    let saved_crate_pos = Vec2::new(430.0, floor_y - 32.0);
    game.crates[0].pos = saved_crate_pos;
    game.crates[0].prev_pos = saved_crate_pos;
    game.crates[0].grounded = true;
    game.player.pos = cp_pos;
    game.player.prev_pos = cp_pos;

    let mut interact_input = InputState::new();
    interact_input.on_key_event(PhysicalKey::Code(KeyCode::KeyW), ElementState::Pressed);
    game.update(dt, &interact_input);
    assert!(game.map.interactives[1].activated);
    assert_eq!(game.player.checkpoint_form, PlayerForm::Beast);

    // 3. After checkpoint, displace crate and collect second Moon, then die
    game.crates[0].pos = Vec2::new(500.0, floor_y - 32.0);
    game.crates[0].active = false;
    game.player.pos = Vec2::new(moon_after_cp.x + 4.0, floor_y - 26.0);
    game.update(dt, &empty_input);
    assert!(game.map.interactives[2].activated);

    game.player.form = PlayerForm::Witch;
    game.player.dead = true;
    for _ in 0..30 {
        game.update(dt, &empty_input);
        if !game.player.dead {
            break;
        }
    }

    // 4. Respawn restores Beast form, keeps first Moon collected (no duplicate), restores second Moon and saved crate
    assert_eq!(game.player.pos, cp_pos);
    assert_eq!(game.player.form, PlayerForm::Beast);
    assert!(
        game.map.interactives[0].activated,
        "Moon collected before checkpoint must stay collected after checkpoint respawn"
    );
    assert!(
        game.map.interactives[1].activated,
        "Activated checkpoint flag must remain set after respawn"
    );
    assert!(
        !game.map.interactives[2].activated,
        "Moon collected after checkpoint must reappear after checkpoint respawn"
    );
    assert!(game.crates[0].active);
    assert!((game.crates[0].pos.x - saved_crate_pos.x).abs() < 1e-4);

    // 5. Full level restart restores both Moons, clears checkpoint, and resets crate to initial spawn
    game.full_restart();
    assert_eq!(game.player.pos, spawn_pos);
    assert_eq!(game.player.form, PlayerForm::Witch);
    assert!(!game.map.interactives[0].activated);
    assert!(!game.map.interactives[1].activated);
    assert!(!game.map.interactives[2].activated);
    assert!((game.crates[0].pos.x - crate_spawn.x).abs() < 1e-4);
}
