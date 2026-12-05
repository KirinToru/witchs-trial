use std::time::Duration;
use crate::engine::time::{sleep_duration_before_spin, update_sleep_margin};

//------------[Verify adaptive sleep margin growth, 18 ms cap, and sleep-vs-spin threshold]-------------------
#[test]
fn test_frame_limiter_adaptive_margin() {
    let base_margin = Duration::from_millis(4);

    // 1. Small or zero overshoot keeps current safety margin intact
    assert_eq!(update_sleep_margin(base_margin, Duration::ZERO), base_margin);
    assert_eq!(
        update_sleep_margin(base_margin, Duration::from_millis(2)),
        base_margin
    );

    // 2. Larger OS timer overshoot raises margin to overshoot + 1 ms
    assert_eq!(
        update_sleep_margin(base_margin, Duration::from_millis(6)),
        Duration::from_millis(7)
    );

    // 3. Extreme OS stall is clamped to the 18 ms upper safety cap
    assert_eq!(
        update_sleep_margin(base_margin, Duration::from_millis(35)),
        Duration::from_millis(18)
    );

    // 4. High FPS cap (300 FPS -> ~3.33 ms budget) skips thread::sleep completely
    let budget_300_fps = Duration::from_secs_f64(1.0 / 300.0);
    assert_eq!(sleep_duration_before_spin(budget_300_fps, base_margin), None);

    // Boundary check: remaining <= margin + 1 ms also stays in pure spin-wait
    assert_eq!(
        sleep_duration_before_spin(Duration::from_millis(5), base_margin),
        None
    );

    // 5. Lower FPS cap (60 FPS -> 15 ms remaining with 4 ms margin) sleeps for 11 ms
    assert_eq!(
        sleep_duration_before_spin(Duration::from_millis(15), base_margin),
        Some(Duration::from_millis(11))
    );
}
