use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::InputState;
use crate::game::{Game, PendingMapTransition};
use crate::map::{DoorObject, InteractiveKind, InteractiveTile, TmxMap};
use crate::physics::AABB;
use crate::player::PlayerForm;

//------------[Build synthetic test room with one floor, optional Moon/crate, and one door]-------------------
fn make_room(
    floor_y: f32,
    spawn_pos: Vec2,
    crate_spawns: Vec<Vec2>,
    interactives: Vec<InteractiveTile>,
    doors: Vec<DoorObject>,
) -> TmxMap {
    let mut map = TmxMap::new_headless(
        20,
        12,
        32.0,
        spawn_pos,
        vec![AABB::from_pos_size(
            Vec2::new(0.0, floor_y),
            Vec2::new(640.0, 32.0),
        )],
        crate_spawns,
        interactives,
    );
    map.doors = doors;
    map
}

//------------[Verify Door Transitions Preserve Room State, Beast Form, and Clear All Rooms on Full Restart]-------------------
#[test]
fn test_door_transition_persists_room_state() {
    let floor_y = 200.0;
    let spawn_a = Vec2::new(32.0, floor_y - 26.0);
    let moon_a = Vec2::new(96.0, floor_y - 32.0);
    let crate_spawn_a = Vec2::new(160.0, floor_y - 32.0);
    let door_a_pos = Vec2::new(320.0, floor_y - 32.0);
    let door_b_pos = Vec2::new(96.0, floor_y - 32.0);

    let build_room_a = || {
        make_room(
            floor_y,
            spawn_a,
            vec![crate_spawn_a],
            vec![InteractiveTile {
                pos: moon_a,
                size: Vec2::splat(32.0),
                kind: InteractiveKind::Moon,
                activated: false,
            }],
            vec![DoorObject {
                pos: door_a_pos,
                size: Vec2::splat(32.0),
                door_id: "main_door".to_string(),
                target_map: "assets/maps/room_b.tmx".to_string(),
                target_door: "return_door".to_string(),
            }],
        )
    };
    let build_room_b = || {
        make_room(
            floor_y,
            Vec2::new(64.0, floor_y - 26.0),
            vec![],
            vec![],
            vec![DoorObject {
                pos: door_b_pos,
                size: Vec2::splat(32.0),
                door_id: "return_door".to_string(),
                target_map: "assets/maps/room_a.tmx".to_string(),
                target_door: "main_door".to_string(),
            }],
        )
    };

    let mut game = Game::new_headless_with_path(build_room_a(), "assets/maps/room_a.tmx");
    let dt = 1.0 / 60.0;
    let empty_input = InputState::new();

    // 1. In room A, collect Moon (becomes Beast) and move crate to a new X position
    game.player.pos = Vec2::new(moon_a.x + 4.0, floor_y - 26.0);
    game.player.grounded = true;
    game.update(dt, &empty_input);
    assert_eq!(game.player.form, PlayerForm::Beast);
    assert!(game.map.interactives[0].activated);

    let moved_crate_x = 224.0;
    game.crates[0].pos.x = moved_crate_x;
    game.crates[0].prev_pos.x = moved_crate_x;

    // 2. Stand at door A and press W to fade out and request transition to room B
    game.player.pos = Vec2::new(door_a_pos.x + 4.0, floor_y - 26.0);
    let mut interact_input = InputState::new();
    interact_input.on_key_event(PhysicalKey::Code(KeyCode::KeyW), ElementState::Pressed);
    game.update(dt, &interact_input);

    for _ in 0..30 {
        if game.pending_map_transition.is_some() {
            break;
        }
        game.update(dt, &empty_input);
    }
    assert_eq!(
        game.pending_map_transition.take(),
        Some(PendingMapTransition::Door {
            target_map: "assets/maps/room_b.tmx".to_string(),
            target_door: "return_door".to_string(),
        })
    );

    // 3. Apply room B transition -> player lands at return_door and keeps Beast form
    game.apply_door_transition(
        build_room_b(),
        "assets/maps/room_b.tmx".to_string(),
        "return_door",
    );
    assert_eq!(game.current_map_path, "assets/maps/room_b.tmx");
    assert_eq!(game.player.form, PlayerForm::Beast);
    let expected_b_x = door_b_pos.x + (32.0 - game.player.size.x) * 0.5;
    assert!((game.player.pos.x - expected_b_x).abs() < 1e-4);
    assert!((game.player.pos.y + game.player.size.y - floor_y).abs() < 1e-4);

    // Clear fade back to 0 before returning through return_door
    for _ in 0..30 {
        game.update(dt, &empty_input);
    }

    // 4. Return from room B back to room A -> collected Moon and moved crate stay persisted
    game.player.pos = Vec2::new(door_b_pos.x + 4.0, floor_y - 26.0);
    game.update(dt, &interact_input);
    for _ in 0..30 {
        if game.pending_map_transition.is_some() {
            break;
        }
        game.update(dt, &empty_input);
    }
    assert_eq!(
        game.pending_map_transition.take(),
        Some(PendingMapTransition::Door {
            target_map: "assets/maps/room_a.tmx".to_string(),
            target_door: "main_door".to_string(),
        })
    );

    game.apply_door_transition(
        build_room_a(),
        "assets/maps/room_a.tmx".to_string(),
        "main_door",
    );
    assert_eq!(game.current_map_path, "assets/maps/room_a.tmx");
    assert_eq!(game.player.form, PlayerForm::Beast);
    assert!(
        game.map.interactives[0].activated,
        "Collected Moon in room A must remain collected after returning via door"
    );
    assert!(
        (game.crates[0].pos.x - moved_crate_x).abs() < 1e-4,
        "Moved crate in room A must keep its saved position after returning via door"
    );

    // 5. Full restart clears room_states, restores Moon/crate, and resets player to Witch at spawn
    game.full_restart();
    assert!(game.room_states.is_empty());
    assert_eq!(game.player.form, PlayerForm::Witch);
    assert!(!game.map.interactives[0].activated);
    assert!((game.crates[0].pos.x - crate_spawn_a.x).abs() < 1e-4);
}
