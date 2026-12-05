use crate::engine::renderer::{FrameCompositePlan, ShaderMode, choose_composite_plan};

//------------[Verify frame composite plan selection for every shader, lighting, and overlay combination]-------------------
#[test]
fn test_frame_composite_plan() {
    // 1. Lighting off + shader off always renders directly onto swapchain
    assert_eq!(
        choose_composite_plan(ShaderMode::Off, false, false),
        FrameCompositePlan::Direct
    );
    assert_eq!(
        choose_composite_plan(ShaderMode::Off, false, true),
        FrameCompositePlan::Direct
    );

    // 2. Lighting off + PSX/CRT shader (e.g. standalone menus) uses one combined post pass
    for shader in [ShaderMode::Psx, ShaderMode::Crt] {
        assert_eq!(
            choose_composite_plan(shader, false, false),
            FrameCompositePlan::SinglePostPass
        );
        assert_eq!(
            choose_composite_plan(shader, false, true),
            FrameCompositePlan::SinglePostPass
        );
    }

    // 3. Lighting on + shader off lights world to swapchain, then draws bright overlays directly
    assert_eq!(
        choose_composite_plan(ShaderMode::Off, true, false),
        FrameCompositePlan::LightingThenDirectOverlay
    );
    assert_eq!(
        choose_composite_plan(ShaderMode::Off, true, true),
        FrameCompositePlan::LightingThenDirectOverlay
    );

    // 4. Normal gameplay (lighting on + PSX/CRT + no overlays) stays on fast single post pass
    assert_eq!(
        choose_composite_plan(ShaderMode::Psx, true, false),
        FrameCompositePlan::SinglePostPass
    );
    assert_eq!(
        choose_composite_plan(ShaderMode::Crt, true, false),
        FrameCompositePlan::SinglePostPass
    );

    // 5. Lighting on + PSX/CRT + overlays splits lighting and shader around bright overlays
    assert_eq!(
        choose_composite_plan(ShaderMode::Psx, true, true),
        FrameCompositePlan::SplitLightingAndShader
    );
    assert_eq!(
        choose_composite_plan(ShaderMode::Crt, true, true),
        FrameCompositePlan::SplitLightingAndShader
    );
}
