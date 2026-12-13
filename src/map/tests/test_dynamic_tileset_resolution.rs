use crate::map::{extract_tileset_mappings, resolve_tile};

//------------[Verify Dynamic Tileset Mapping, Embedded Metadata, and Local GID Resolution]-------------------
#[test]
fn test_dynamic_tileset_resolution() {
    let xml = r#"<map>
        <tileset firstgid="1" source="../tilesets/ts_main.tsx"/>
        <tileset firstgid="65" source="../tilesets/ts_bricks.tsx"/>
        <tileset firstgid="71" source="../tilesets/ts_prototype.tsx"/>
        <tileset firstgid="103" source="../tilesets/ts_castle.tsx"/>
        <tileset firstgid="159" name="inline_decor" tilewidth="32" tileheight="32" tilecount="16" columns="4">
            <image source="../tilesets/inline_decor.png" width="128" height="128"/>
        </tileset>
    </map>"#;

    let mappings = extract_tileset_mappings(xml);
    assert_eq!(mappings.len(), 5);

    // GID 1 -> ts_main (functional), local 0
    let (m1, l1) = resolve_tile(1, &mappings).expect("Should resolve GID 1");
    assert!(m1.is_functional);
    assert_eq!(m1.source, "../tilesets/ts_main.tsx");
    assert_eq!(l1, 0);

    // GID 9 -> ts_main (functional), local 8 (SolidWall)
    let (m9, l9) = resolve_tile(9, &mappings).expect("Should resolve GID 9");
    assert!(m9.is_functional);
    assert_eq!(l9, 8);

    // GID 65 -> ts_bricks (decorative), local 0
    let (m65, l65) = resolve_tile(65, &mappings).expect("Should resolve GID 65");
    assert!(!m65.is_functional);
    assert_eq!(m65.source, "../tilesets/ts_bricks.tsx");
    assert_eq!(l65, 0);

    // GID 108 -> ts_castle (decorative, never falls back to functional ts_main), local 5
    let (m108, l108) = resolve_tile(108, &mappings).expect("Should resolve GID 108");
    assert!(!m108.is_functional);
    assert_eq!(m108.source, "../tilesets/ts_castle.tsx");
    assert_eq!(l108, 5);

    // GID 162 -> embedded inline_decor tileset with parsed <image> metadata, local 3
    let (m162, l162) = resolve_tile(162, &mappings).expect("Should resolve GID 162");
    assert!(!m162.is_functional);
    assert!(m162.source.is_empty());
    assert_eq!(l162, 3);
    let embedded = m162
        .embedded_meta
        .as_ref()
        .expect("Embedded <tileset> should extract TsxMetadata");
    assert_eq!(embedded.image_source, "../tilesets/inline_decor.png");
    assert_eq!(embedded.grid_dimensions(), (4.0, 4.0));
}
