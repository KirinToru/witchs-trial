use glam::Vec2;
use crate::map::{
    DEFAULT_LIGHT_COLOR, DEFAULT_LIGHT_INTENSITY, DEFAULT_LIGHT_RADIUS, extract_light_objects,
};

//------------[Verify TMX light object parsing for custom properties, hex colors, and defaults]-------------------
#[test]
fn test_parse_tmx_light_objects() {
    let xml = r##"
    <map version="1.10" width="20" height="15" tilewidth="32" tileheight="32">
      <objectgroup name="Lights">
        <object id="1" class="light" x="100" y="200">
          <properties>
            <property name="radius" type="float" value="180.5"/>
            <property name="intensity" type="float" value="1.4"/>
            <property name="color" type="string" value="#66aaff"/>
          </properties>
        </object>
        <object id="2" type="Light" x="64" y="96" width="32" height="32" gid="45">
          <properties>
            <property name="color" type="color" value="#ffffaa55"/>
          </properties>
        </object>
        <object id="3" name="light_broken" x="300" y="400" width="16" height="16">
          <properties>
            <property name="radius" value="not_a_number"/>
            <property name="intensity" value="99.0"/>
            <property name="color" value="#xyz"/>
          </properties>
        </object>
        <object id="4" name="not_a_lamp" x="10" y="10" width="32" height="32"/>
      </objectgroup>
    </map>
    "##;

    let lights = extract_light_objects(xml, 32.0);
    assert_eq!(lights.len(), 3);

    // 1. Point object with explicit radius, intensity, and #RRGGBB hex color
    assert_eq!(lights[0].pos, Vec2::new(100.0, 200.0));
    assert!((lights[0].radius - 180.5).abs() < 1e-4);
    assert!((lights[0].intensity - 1.4).abs() < 1e-4);
    assert!((lights[0].color[0] - (0x66 as f32 / 255.0)).abs() < 1e-4);
    assert!((lights[0].color[1] - (0xaa as f32 / 255.0)).abs() < 1e-4);
    assert!((lights[0].color[2] - 1.0).abs() < 1e-4);

    // 2. Tile Object converts bottom-left (64, 96) to center (80, 80) and parses Tiled #AARRGGBB color
    assert_eq!(lights[1].pos, Vec2::new(80.0, 80.0));
    assert_eq!(lights[1].radius, DEFAULT_LIGHT_RADIUS);
    assert_eq!(lights[1].intensity, DEFAULT_LIGHT_INTENSITY);
    assert!((lights[1].color[0] - 1.0).abs() < 1e-4);
    assert!((lights[1].color[1] - (0xaa as f32 / 255.0)).abs() < 1e-4);
    assert!((lights[1].color[2] - (0x55 as f32 / 255.0)).abs() < 1e-4);

    // 3. Invalid radius and hex color fall back safely while oversized intensity clamps to 3.0
    assert_eq!(lights[2].pos, Vec2::new(308.0, 408.0));
    assert_eq!(lights[2].radius, DEFAULT_LIGHT_RADIUS);
    assert_eq!(lights[2].intensity, 3.0);
    assert_eq!(lights[2].color, DEFAULT_LIGHT_COLOR);
}
