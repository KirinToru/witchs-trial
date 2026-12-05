use crate::engine::renderer::compute_aspect_viewport;

//------------[Verify 16:9 letterbox/pillarbox viewport math across window ratios]-------------------
#[test]
fn test_aspect_viewport_16_9() {
    // Exact 16:9 resolutions fill 100% of the window with zero black bars
    assert_eq!(compute_aspect_viewport(1280, 720), (0.0, 0.0, 1280.0, 720.0));
    assert_eq!(compute_aspect_viewport(1920, 1080), (0.0, 0.0, 1920.0, 1080.0));

    // 16:10 window adds top and bottom letterbox bars while keeping 16:9 content
    assert_eq!(compute_aspect_viewport(1920, 1200), (0.0, 60.0, 1920.0, 1080.0));

    // 21:9 ultrawide window adds left and right pillarbox bars while keeping 16:9 content
    assert_eq!(compute_aspect_viewport(2560, 1080), (320.0, 0.0, 1920.0, 1080.0));

    // 4:3 window adds top and bottom letterbox bars with exact 16:9 content (1024x576)
    assert_eq!(compute_aspect_viewport(1024, 768), (0.0, 96.0, 1024.0, 576.0));

    // Zero-sized or minimized windows return a safe zero rectangle without panicking
    assert_eq!(compute_aspect_viewport(0, 0), (0.0, 0.0, 0.0, 0.0));
    assert_eq!(compute_aspect_viewport(0, 720), (0.0, 0.0, 0.0, 0.0));
    assert_eq!(compute_aspect_viewport(1280, 0), (0.0, 0.0, 0.0, 0.0));
}
