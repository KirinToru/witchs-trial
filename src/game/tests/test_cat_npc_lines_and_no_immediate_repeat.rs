use glam::Vec2;
use crate::game::npc::{CAT_SPEECH_DURATION, CatNpc, parse_cat_lines};

//------------[Verify cat_lines.cfg Parsing, No-Immediate-Repeat Speech, and Timer Fadeout]-------------------
#[test]
fn test_cat_npc_lines_and_no_immediate_repeat() {
    // 1. Parse cat_lines.cfg ignoring comments and blank lines
    let cfg = "# Header comment\n\nMiau\nMeow # inline comment\nMrrr...\n   \n";
    let lines = parse_cat_lines(cfg);
    assert_eq!(lines, vec!["Miau", "Meow", "Mrrr..."]);

    // Empty config falls back safely to a single "Meow" entry
    let fallback = parse_cat_lines("# only comments\n   \n");
    assert_eq!(fallback, vec!["Meow"]);

    // 2. Repeated interactions on a 2-line and 3-line pool never repeat the same line back-to-back
    let mut cat = CatNpc::new(Vec2::new(64.0, 128.0));
    let mut rng = 0x1234_5678_9ABC_DEF0;
    let two_lines = vec!["Miau".to_string(), "Meow".to_string()];
    let mut prev_text: Option<String> = None;

    for _ in 0..25 {
        cat.speak_random(&two_lines, &mut rng);
        let current = cat
            .speech_text
            .clone()
            .expect("speak_random must populate speech_text");
        assert_eq!(cat.speech_timer, CAT_SPEECH_DURATION);
        if let Some(prev) = &prev_text {
            assert_ne!(
                prev, &current,
                "CatNpc must never repeat the same speech line twice in a row"
            );
        }
        prev_text = Some(current);
    }

    // 3. Updating past speech_duration clears speech_text and advances animation frames
    cat.update(0.5, 15);
    assert!(cat.speech_text.is_some());
    assert!(cat.anim_frame > 0);

    cat.update(CAT_SPEECH_DURATION, 15);
    assert!(cat.speech_text.is_none());
    assert_eq!(cat.speech_timer, 0.0);
}
