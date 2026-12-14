use crate::engine::assets;

//------------[Verify Embedded Assets Load Witch Strips, NPC Assets, levels.cfg, and Bundled Maps]-------------------
#[test]
fn test_embedded_assets_available() {
    // 1. Verify bundled Witch animation PNG strips load with valid PNG headers
    for path in [
        "assets/player/witch/idle.png",
        "assets/player/witch/run.png",
        "assets/player/witch/crouch.png",
        "assets/player/witch/dash.png",
        "assets/player/witch/slide.png",
    ] {
        let bytes = assets::load_bytes(path)
            .unwrap_or_else(|e| panic!("{} must load from disk or embedded bundle: {}", path, e));
        assert!(!bytes.is_empty());
        assert_eq!(&bytes[0..4], &[0x89, b'P', b'N', b'G']);
    }

    // 2. Verify Witch animation timing configuration loads cleanly
    let anim_cfg = assets::load_string("assets/player/witch/anim.cfg")
        .expect("assets/player/witch/anim.cfg must load from disk or embedded bundle");
    assert!(anim_cfg.contains("run="));
    assert!(anim_cfg.contains("crouch="));
    assert!(anim_cfg.contains("slide="));
    assert!(anim_cfg.contains("dash_freeze="));

    // 3. Verify Cat NPC spritesheet, speech lines config, and campaign levels.cfg are bundled
    let cat_bytes = assets::load_bytes("assets/npc/ss_cat.png")
        .expect("assets/npc/ss_cat.png must load from disk or embedded bundle");
    assert_eq!(&cat_bytes[0..4], &[0x89, b'P', b'N', b'G']);

    let cat_lines = assets::load_string("assets/npc/cat_lines.cfg")
        .expect("assets/npc/cat_lines.cfg must load from disk or embedded bundle");
    assert!(!cat_lines.trim().is_empty());

    let levels_cfg = assets::load_string("assets/maps/levels.cfg")
        .expect("assets/maps/levels.cfg must load from disk or embedded bundle");
    assert!(levels_cfg.contains("start=demo.tmx"));

    // 4. Verify map list includes active bundled TMX files and excludes removed test maps
    let maps = assets::list_maps();
    assert!(maps.contains(&"demo.tmx".to_string()));
    assert!(maps.contains(&"secret.tmx".to_string()));
    assert!(!maps.contains(&"test_tilesets.tmx".to_string()));
    assert!(!maps.contains(&"test_func.tmx".to_string()));
}
