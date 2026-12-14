use crate::engine::assets;
use crate::map::{
    InteractiveKind, TmxMap, TsxMetadata, parse_tsx_metadata, resolve_asset_relative_path,
};

//------------[Verify TSX Metadata Parsing, Relative Path Resolution, and Production TMX Map Loading]-------------------
#[test]
fn test_tsx_dynamic_tileset_loading() {
    // 1. Verify relative path normalization from TMX -> TSX -> PNG (including Windows separators)
    let tsx_path = resolve_asset_relative_path("assets/maps/demo.tmx", "../tilesets/ts_castle.tsx");
    assert_eq!(tsx_path, "assets/tilesets/ts_castle.tsx");
    let png_path = resolve_asset_relative_path(&tsx_path, "ts_castle.png");
    assert_eq!(png_path, "assets/tilesets/ts_castle.png");
    let win_path =
        resolve_asset_relative_path("assets\\maps\\demo.tmx", "..\\tilesets\\ts_castle_extra.tsx");
    assert_eq!(win_path, "assets/tilesets/ts_castle_extra.tsx");

    // 2. Verify parse_tsx_metadata parses real ts_castle.tsx and ts_castle_extra.tsx cleanly
    for tsx_file in [
        "assets/tilesets/ts_castle.tsx",
        "assets/tilesets/ts_castle_extra.tsx",
    ] {
        let tsx_xml = assets::load_string(tsx_file)
            .unwrap_or_else(|e| panic!("{} should load: {}", tsx_file, e));
        let meta: TsxMetadata = parse_tsx_metadata(&tsx_xml)
            .unwrap_or_else(|e| panic!("{} should parse: {}", tsx_file, e));
        assert_eq!(meta.tile_width, 32);
        assert_eq!(meta.tile_height, 32);
        assert_eq!(meta.tile_count, 56);
        assert_eq!(meta.columns, 8);
        assert_eq!(meta.image_width, 256);
        assert_eq!(meta.image_height, 224);
        assert_eq!(meta.grid_dimensions(), (8.0, 7.0));

        let resolved_img = resolve_asset_relative_path(tsx_file, &meta.image_source);
        let img_bytes = assets::load_bytes(&resolved_img)
            .unwrap_or_else(|e| panic!("{} should exist: {}", resolved_img, e));
        assert_eq!(&img_bytes[0..4], &[0x89, b'P', b'N', b'G']);
    }

    // 3. Verify all production maps in assets/maps/ (demo.tmx and secret.tmx) parse cleanly
    for (map_file, expected_tilesets) in [
        ("assets/maps/demo.tmx", 5usize),
        ("assets/maps/secret.tmx", 3usize),
    ] {
        let map = TmxMap::load_headless_from_file(map_file)
            .unwrap_or_else(|e| panic!("{} should load headlessly: {}", map_file, e));

        assert_eq!(
            map.tilesets.len(),
            expected_tilesets,
            "{} should load {} TSX tilesets",
            map_file,
            expected_tilesets
        );
        let functional_count = map.tilesets.iter().filter(|ts| ts.is_functional).count();
        let decorative_count = map.tilesets.iter().filter(|ts| !ts.is_functional).count();
        assert_eq!(functional_count, 1, "{} must have exactly one ts_main tileset", map_file);
        assert_eq!(
            decorative_count,
            expected_tilesets - 1,
            "{} must have {} decorative tilesets",
            map_file,
            expected_tilesets - 1
        );

        let decorative_visuals = map
            .visuals
            .iter()
            .filter(|v| !map.tilesets[v.tileset_idx].is_functional)
            .count();
        assert!(
            decorative_visuals > 0,
            "{} must produce visible non-functional decorative tiles",
            map_file
        );

        let has_spawn = map
            .interactives
            .iter()
            .any(|i| i.kind == InteractiveKind::SpawnPoint);
        assert!(has_spawn, "{} must decode a SpawnPoint from ts_main", map_file);
        assert!(
            !map.solid_colliders.is_empty(),
            "{} must decode merged solid colliders from ts_main",
            map_file
        );

        // Ensure decorative floor tiles are never misinterpreted as dozens of ts_main Moon items
        let moon_count = map
            .interactives
            .iter()
            .filter(|i| i.kind == InteractiveKind::Moon)
            .count();
        assert!(
            moon_count <= 4,
            "{} decoded unexpected Moon count ({}); decorative tiles must not map to ts_main",
            map_file,
            moon_count
        );

        // Verify note Tile Objects resolve to decorative ts_castle instead of functional ts_main
        for note in &map.notes {
            if let Some(vis) = &note.visual {
                assert!(
                    !map.tilesets[vis.tileset_idx].is_functional,
                    "Note tile visual in {} should resolve to a decorative tileset",
                    map_file
                );
            }
        }
    }
}
