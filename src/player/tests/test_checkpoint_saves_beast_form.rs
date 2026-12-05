use glam::Vec2;
use winit::event::ElementState;
use winit::keyboard::{KeyCode, PhysicalKey};
use crate::engine::{InputState, SfxEvent};
use crate::map::{InteractiveKind, InteractiveTile};
use crate::physics::AABB;
use crate::player::{Player, PlayerForm};

//------------[Verify Checkpoint Saves and Restores Player Form (Witch or Beast) Across Reset]-------------------
#[test]
fn test_checkpoint_saves_beast_form() {
    let floor_y = 200.0;
    let floor = vec![AABB::from_pos_size(
        Vec2::new(0.0, floor_y),
        Vec2::new(600.0, 32.0),
    )];
    let dt = 1.0 / 60.0;

    let cp1_pos = Vec2::new(150.0, floor_y - 32.0);
    let cp2_pos = Vec2::new(300.0, floor_y - 32.0);
    let mut interactives = vec![
        InteractiveTile {
            pos: Vec2::new(80.0, floor_y - 32.0),
            size: Vec2::splat(32.0),
            kind: InteractiveKind::Moon,
            activated: false,
        },
        InteractiveTile {
            pos: cp1_pos,
            size: Vec2::splat(32.0),
            kind: InteractiveKind::Checkpoint,
            activated: false,
        },
        InteractiveTile {
            pos: cp2_pos,
            size: Vec2::splat(32.0),
            kind: InteractiveKind::Checkpoint,
            activated: false,
        },
    ];

    // 1. Collect Moon and transform into Beast
    let mut player = Player::new_headless(Vec2::new(84.0, floor_y - 26.0));
    player.grounded = true;
    let empty_input = InputState::new();
    player.update(
        dt,
        &empty_input,
        &floor,
        &[],
        &[],
        &[],
        &[],
        &mut [],
        &mut interactives,
    );
    assert_eq!(player.form, PlayerForm::Beast);
    assert!(interactives[0].activated);

    // 2. Activate first checkpoint while in Beast form -> must save Beast state
    player.pos = cp1_pos;
    player.prev_pos = cp1_pos;
    player.pending_sfx.clear();
    let mut interact_input = InputState::new();
    interact_input.on_key_event(PhysicalKey::Code(KeyCode::KeyW), ElementState::Pressed);

    player.update(
        dt,
        &interact_input,
        &floor,
        &[],
        &[],
        &[],
        &[],
        &mut [],
        &mut interactives,
    );
    assert!(interactives[1].activated);
    assert_eq!(player.checkpoint_pos, cp1_pos);
    assert_eq!(player.checkpoint_form, PlayerForm::Beast);
    assert!(player.pending_sfx.contains(&SfxEvent::Checkpoint));

    // 3. Even after losing Beast form or dying, reset restores Beast form at checkpoint 1
    player.form = PlayerForm::Witch;
    player.dead = true;
    player.reset(player.checkpoint_pos);
    assert!(!player.dead);
    assert_eq!(player.pos, cp1_pos);
    assert_eq!(player.form, PlayerForm::Beast);

    // 4. Activating checkpoint 2 in Witch form overwrites saved checkpoint form to Witch
    player.form = PlayerForm::Witch;
    player.pos = cp2_pos;
    player.prev_pos = cp2_pos;
    player.update(
        dt,
        &interact_input,
        &floor,
        &[],
        &[],
        &[],
        &[],
        &mut [],
        &mut interactives,
    );
    assert_eq!(player.checkpoint_pos, cp2_pos);
    assert_eq!(player.checkpoint_form, PlayerForm::Witch);
    player.reset(player.checkpoint_pos);
    assert_eq!(player.form, PlayerForm::Witch);

    // 5. Returning to already-activated checkpoint 2 as Beast updates saved form cleanly
    player.form = PlayerForm::Beast;
    player.pos = cp2_pos;
    player.prev_pos = cp2_pos;
    player.pending_sfx.clear();
    player.update(
        dt,
        &interact_input,
        &floor,
        &[],
        &[],
        &[],
        &[],
        &mut [],
        &mut interactives,
    );
    assert_eq!(player.checkpoint_form, PlayerForm::Beast);
    assert!(player.pending_sfx.contains(&SfxEvent::Checkpoint));
}
