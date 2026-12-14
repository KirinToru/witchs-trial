use glam::Vec2;
use crate::map::{LevelConfig, extract_door_objects};

//------------[Verify TMX DoorObject Parsing and levels.cfg Progression Rules]-------------------
#[test]
fn test_parse_tmx_door_objects_and_levels_cfg() {
    let tmx = r#"<map version="1.10" width="20" height="15" tilewidth="32" tileheight="32">
        <objectgroup name="Doors">
            <object id="1" name="door_secret" class="door" x="128" y="256" width="32" height="64">
                <properties>
                    <property name="door_id" value="to_secret"/>
                    <property name="target_map" value="secret.tmx"/>
                    <property name="target_door" value="from_main"/>
                </properties>
            </object>
            <object id="2" name="door_exit" type="Door" gid="5" x="320" y="192" width="32" height="32">
                <properties>
                    <property name="target_map" value="assets/maps/demo.tmx"/>
                </properties>
            </object>
            <object id="3" name="not_a_door" x="64" y="64" width="32" height="32"/>
        </objectgroup>
    </map>"#;

    let doors = extract_door_objects(tmx);
    assert_eq!(doors.len(), 2);

    // 1. Rectangle door preserves top-left pos, explicit door_id, normalized target_map, and target_door
    assert_eq!(doors[0].pos, Vec2::new(128.0, 256.0));
    assert_eq!(doors[0].size, Vec2::new(32.0, 64.0));
    assert_eq!(doors[0].door_id, "to_secret");
    assert_eq!(doors[0].target_map, "assets/maps/secret.tmx");
    assert_eq!(doors[0].target_door, "from_main");

    // 2. Tile Object door adjusts bottom-left Y by height, falls back door_id to name, allows empty target_door
    assert_eq!(doors[1].pos, Vec2::new(320.0, 160.0));
    assert_eq!(doors[1].size, Vec2::new(32.0, 32.0));
    assert_eq!(doors[1].door_id, "door_exit");
    assert_eq!(doors[1].target_map, "assets/maps/demo.tmx");
    assert!(doors[1].target_door.is_empty());

    // 3. LevelConfig parses start map, next.<map> links, comments, and falls back safely
    let cfg = LevelConfig::parse_from_str(
        r#"
        # Campaign progression
        start = level1.tmx
        next.level1.tmx = level2.tmx # inline comment
        next.assets/maps/level2.tmx = level3.tmx
        "#,
    );
    assert_eq!(cfg.start_map(), "assets/maps/level1.tmx");
    assert_eq!(
        cfg.next_map_for("level1.tmx").as_deref(),
        Some("assets/maps/level2.tmx")
    );
    assert_eq!(
        cfg.next_map_for("assets/maps/level2.tmx").as_deref(),
        Some("assets/maps/level3.tmx")
    );
    assert_eq!(cfg.next_map_for("level3.tmx"), None);

    // Empty config falls back to default demo.tmx
    let empty_cfg = LevelConfig::parse_from_str("# only comments\n\n");
    assert_eq!(empty_cfg.start_map(), "assets/maps/demo.tmx");
}
