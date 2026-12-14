use std::io::Cursor;
use glam::Vec2;
use rodio::Decoder;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::{InputState, SfxEvent, assets};
use crate::game::{Game, SAVED_POPUP_DURATION};
use crate::map::{InteractiveKind, InteractiveTile, TmxMap};
use crate::physics::AABB;

//------------[Verify Checkpoint SFX and Floating Saved Popup Trigger on Every Checkpoint Activation]-------------------
#[test]
fn test_checkpoint_sfx_and_saved_popup_on_multiple_checkpoints() {
    let floor_y = 200.0;
    let spawn_pos = Vec2::new(32.0, floor_y - 26.0);
    let cp_a = Vec2::new(128.0, floor_y - 32.0);
    let cp_b = Vec2::new(320.0, floor_y - 32.0);

    let map = TmxMap::new_headless(
        20,
        12,
        32.0,
        spawn_pos,
        vec![AABB::from_pos_size(
            Vec2::new(0.0, floor_y),
            Vec2::new(640.0, 32.0),
        )],
        vec![],
        vec![
            InteractiveTile {
                pos: cp_a,
                size: Vec2::splat(32.0),
                kind: InteractiveKind::Checkpoint,
                activated: false,
            },
            InteractiveTile {
                pos: cp_b,
                size: Vec2::splat(32.0),
                kind: InteractiveKind::Checkpoint,
                activated: false,
            },
        ],
    );

    let mut game = Game::new_headless(map);
    let dt = 1.0 / 60.0;
    let empty_input = InputState::new();

    // 1. Pressing W at checkpoint A emits Checkpoint SFX once and spawns Saved popup over A
    game.player.pos = Vec2::new(cp_a.x + 7.0, floor_y - 26.0);
    game.player.prev_pos = game.player.pos;
    game.player.grounded = true;
    game.player.pending_sfx.clear();

    let mut w_input = InputState::new();
    w_input.on_key_event(PhysicalKey::Code(KeyCode::KeyW), ElementState::Pressed);
    game.update(dt, &w_input);

    let sfx_a = game
        .player
        .pending_sfx
        .iter()
        .filter(|&&e| e == SfxEvent::Checkpoint)
        .count();
    assert_eq!(sfx_a, 1, "First checkpoint A must emit Checkpoint SFX once");
    assert_eq!(game.player.checkpoint_pos, cp_a);
    assert!(game.map.interactives[0].activated);
    assert_eq!(game.saved_popups.len(), 1);
    assert_eq!(game.saved_popups[0].pos, cp_a);
    assert!((game.saved_popups[0].timer - SAVED_POPUP_DURATION).abs() < 1e-5);

    // 2. Moving to checkpoint B and pressing ArrowUp also emits Checkpoint SFX and spawns Saved popup over B
    game.update(0.3, &empty_input);
    game.player.pos = Vec2::new(cp_b.x + 7.0, floor_y - 26.0);
    game.player.prev_pos = game.player.pos;
    game.player.pending_sfx.clear();

    let mut up_input = InputState::new();
    up_input.on_key_event(PhysicalKey::Code(KeyCode::ArrowUp), ElementState::Pressed);
    game.update(dt, &up_input);

    let sfx_b = game
        .player
        .pending_sfx
        .iter()
        .filter(|&&e| e == SfxEvent::Checkpoint)
        .count();
    assert_eq!(
        sfx_b, 1,
        "Second checkpoint B must also emit Checkpoint SFX once"
    );
    assert_eq!(game.player.checkpoint_pos, cp_b);
    assert!(game.map.interactives[1].activated);
    assert!(
        game.saved_popups
            .iter()
            .any(|p| p.pos == cp_b && (p.timer - SAVED_POPUP_DURATION).abs() < 1e-5),
        "Saved popup must be spawned above checkpoint B"
    );

    // 3. Returning to already-activated checkpoint A (and re-saving twice in a row) still emits SFX and refreshes popup
    game.update(0.4, &empty_input);
    game.player.pos = Vec2::new(cp_a.x + 7.0, floor_y - 26.0);
    game.player.prev_pos = game.player.pos;
    game.player.pending_sfx.clear();
    game.update(dt, &w_input);

    let sfx_re_a = game
        .player
        .pending_sfx
        .iter()
        .filter(|&&e| e == SfxEvent::Checkpoint)
        .count();
    assert_eq!(
        sfx_re_a, 1,
        "Returning to already-activated checkpoint A must still emit Checkpoint SFX"
    );
    assert_eq!(game.player.checkpoint_pos, cp_a);

    // Re-saving immediately on the same active checkpoint A without changing form must still emit SFX and not duplicate popup
    game.update(0.2, &empty_input);
    game.player.pending_sfx.clear();
    game.update(dt, &w_input);

    let sfx_same_a = game
        .player
        .pending_sfx
        .iter()
        .filter(|&&e| e == SfxEvent::Checkpoint)
        .count();
    assert_eq!(
        sfx_same_a, 1,
        "Re-saving at the active checkpoint A must always emit Checkpoint SFX"
    );
    let popups_at_a = game.saved_popups.iter().filter(|p| p.pos == cp_a).count();
    assert_eq!(
        popups_at_a, 1,
        "Re-saving at checkpoint A must refresh the existing Saved popup without duplicating it"
    );
    let popup_a = game
        .saved_popups
        .iter()
        .find(|p| p.pos == cp_a)
        .expect("Popup at A must exist");
    assert!((popup_a.timer - SAVED_POPUP_DURATION).abs() < 1e-5);

    // 4. Advancing past SAVED_POPUP_DURATION expires and removes all popups cleanly
    game.update(SAVED_POPUP_DURATION + 0.1, &empty_input);
    assert!(
        game.saved_popups.is_empty(),
        "Saved popups must expire and disappear after SAVED_POPUP_DURATION"
    );

    // 5. Verify production demo.tmx loads all 3 checkpoints as InteractiveKind::Checkpoint
    let demo = TmxMap::load_headless_from_file("assets/maps/demo.tmx")
        .expect("demo.tmx must load headlessly");
    let demo_cp_count = demo
        .interactives
        .iter()
        .filter(|i| i.kind == InteractiveKind::Checkpoint)
        .count();
    assert_eq!(
        demo_cp_count, 3,
        "demo.tmx must decode all 3 checkpoints as InteractiveKind::Checkpoint"
    );

    // 6. Verify bundled checkpoint.wav decodes cleanly across repeated playbacks
    let sfx_bytes = assets::load_bytes("assets/audio/sfx/checkpoint.wav")
        .expect("checkpoint.wav must exist in bundled assets");
    for attempt in 0..3 {
        let len = sfx_bytes.len() as u64;
        let mut decoder = Decoder::builder()
            .with_data(Cursor::new(sfx_bytes.clone()))
            .with_byte_len(len)
            .with_seekable(true)
            .build()
            .unwrap_or_else(|err| panic!("checkpoint.wav decode #{} failed: {}", attempt, err));
        let non_zero = decoder
            .by_ref()
            .take(4096)
            .any(|sample: f32| sample.abs() > 1e-4);
        assert!(
            non_zero,
            "checkpoint.wav decode #{} must yield audible non-zero samples",
            attempt
        );
    }
}
