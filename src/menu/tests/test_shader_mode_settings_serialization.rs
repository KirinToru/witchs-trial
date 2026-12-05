use crate::engine::ShaderMode;
use crate::menu::GameSettings;

//------------[Verify shader_mode serialization, legacy psx_shader compatibility, and fallback]-------------------
#[test]
fn test_shader_mode_settings_serialization() {
    // 1. Serialize all three shader modes to lowercase config values
    for (mode, expected) in [
        (ShaderMode::Psx, "shader_mode=psx"),
        (ShaderMode::Crt, "shader_mode=crt"),
        (ShaderMode::Off, "shader_mode=off"),
    ] {
        let settings = GameSettings {
            shader_mode: mode,
            ..Default::default()
        };
        let config = settings.to_config_string();
        assert!(
            config.contains(expected),
            "Expected config to contain '{}', got:\n{}",
            expected,
            config
        );
    }

    // 2. Parse shader_mode=psx|crt|off (case-insensitive)
    let mut loaded_crt = GameSettings::default();
    loaded_crt.parse_from_str("window_mode=Windowed\nshader_mode=CRT\n");
    assert_eq!(loaded_crt.shader_mode, ShaderMode::Crt);

    let mut loaded_off = GameSettings::default();
    loaded_off.parse_from_str("shader_mode=off\n");
    assert_eq!(loaded_off.shader_mode, ShaderMode::Off);

    let mut loaded_psx = GameSettings {
        shader_mode: ShaderMode::Off,
        ..Default::default()
    };
    loaded_psx.parse_from_str("shader_mode=psx\n");
    assert_eq!(loaded_psx.shader_mode, ShaderMode::Psx);

    // 3. Backward compatibility with legacy psx_shader=true|false configs
    let mut legacy_false = GameSettings::default();
    legacy_false.parse_from_str("window_mode=Windowed\npsx_shader=false\n");
    assert_eq!(legacy_false.shader_mode, ShaderMode::Off);

    let mut legacy_true = GameSettings {
        shader_mode: ShaderMode::Off,
        ..Default::default()
    };
    legacy_true.parse_from_str("window_mode=Windowed\npsx_shader=true\n");
    assert_eq!(legacy_true.shader_mode, ShaderMode::Psx);

    // 4. Safe fallback to default PSX when key is missing or invalid
    let mut invalid_loaded = GameSettings::default();
    invalid_loaded.parse_from_str("shader_mode=unknown_filter\nvoxel_shader=false\n");
    assert_eq!(invalid_loaded.shader_mode, ShaderMode::Psx);
}
