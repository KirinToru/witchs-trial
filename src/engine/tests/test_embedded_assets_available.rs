use crate::engine::assets;

//------------[Verify Embedded Assets Load Witch Strips, anim.cfg, and Builtin TMX Maps]-------------------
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

    // 3. Verify map list includes active bundled TMX files and excludes removed test_tilesets.tmx
    let maps = assets::list_maps();
    assert!(maps.contains(&"demo.tmx".to_string()));
    assert!(maps.contains(&"test_func.tmx".to_string()));
    assert!(!maps.contains(&"test_tilesets.tmx".to_string()));
}
