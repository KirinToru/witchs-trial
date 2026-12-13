use crate::game::render::MOON_LIGHT_COLOR;
use crate::map::{TmxMap, calc_tile_uv};

//------------[Verify ts_main Moon/Crate UV Coordinates and Pale-Yellow Moon Light Color]-------------------
#[test]
fn test_ts_main_moon_and_crate_uv_and_light() {
    let eps = 1e-6;
    let map = TmxMap::load_headless_from_file("assets/maps/demo.tmx")
        .expect("demo.tmx must load headlessly");

    // 1. functional_tileset() locates ts_main (8x8 grid)
    let ts_main = map
        .functional_tileset()
        .expect("demo.tmx must provide functional ts_main tileset");
    assert!(ts_main.is_functional);
    assert_eq!(ts_main.name, "ts_main");
    assert!((ts_main.cols - 8.0).abs() < eps);
    assert!((ts_main.rows - 8.0).abs() < eps);

    // 2. Moon (local_id == 1) resolves to column 1, row 0
    let (m_u0, m_u1, m_v0, m_v1) = calc_tile_uv(1, ts_main.cols, ts_main.rows);
    assert!((m_u0 - 1.0 / 8.0).abs() < eps);
    assert!((m_u1 - 2.0 / 8.0).abs() < eps);
    assert!((m_v0 - 0.0).abs() < eps);
    assert!((m_v1 - 1.0 / 8.0).abs() < eps);

    // 3. Pushable crate (local_id == 10) resolves to column 2, row 1
    let (c_u0, c_u1, c_v0, c_v1) = calc_tile_uv(10, ts_main.cols, ts_main.rows);
    assert!((c_u0 - 2.0 / 8.0).abs() < eps);
    assert!((c_u1 - 3.0 / 8.0).abs() < eps);
    assert!((c_v0 - 1.0 / 8.0).abs() < eps);
    assert!((c_v1 - 2.0 / 8.0).abs() < eps);

    // 4. Moon point light uses a bright pale-yellow RGB tint
    let [r, g, b] = MOON_LIGHT_COLOR;
    assert!(r >= 0.95, "Moon light red channel should be >= 0.95, got {}", r);
    assert!(g >= 0.90, "Moon light green channel should be >= 0.90, got {}", g);
    assert!(b < g, "Moon light blue channel ({}) should be lower than green ({})", b, g);
}
