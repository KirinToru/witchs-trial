use std::time::{Duration, Instant};

// Upper safety cap for adaptive OS sleep margin so slow timers never grow unbounded
const MAX_SLEEP_MARGIN: Duration = Duration::from_millis(18);
// Minimum remaining lead above sleep margin required before calling thread::sleep
const MIN_SLEEP_LEAD: Duration = Duration::from_millis(1);

//------------[Return default OS sleep safety margin for frame pacing]-------------------
fn default_sleep_margin() -> Duration {
    #[cfg(target_os = "windows")]
    {
        Duration::from_millis(4)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Duration::from_millis(2)
    }
}

//------------[Raise adaptive sleep margin after OS sleep overshoot up to 18 ms cap]-------------------
pub(crate) fn update_sleep_margin(current: Duration, overshoot: Duration) -> Duration {
    if overshoot.is_zero() {
        return current.min(MAX_SLEEP_MARGIN);
    }
    let padded = overshoot.saturating_add(Duration::from_millis(1));
    current.max(padded).min(MAX_SLEEP_MARGIN)
}

//------------[Compute safe OS sleep slice before spin-wait, or None when window is too short]-------------------
pub(crate) fn sleep_duration_before_spin(
    remaining: Duration,
    margin: Duration,
) -> Option<Duration> {
    if remaining > margin.saturating_add(MIN_SLEEP_LEAD) {
        Some(remaining - margin)
    } else {
        None
    }
}

pub struct TimeAccumulator {
    fixed_dt: f32,
    accumulator: f32,
    last_time: Instant,
}

impl TimeAccumulator {
    //------------[Create time accumulator]-------------------
    pub fn new(fixed_hz: f32) -> Self {
        let safe_hz = if fixed_hz > 0.0 && fixed_hz.is_finite() {
            fixed_hz
        } else {
            60.0
        };
        Self {
            fixed_dt: 1.0 / safe_hz,
            accumulator: 0.0,
            last_time: Instant::now(),
        }
    }

    //------------[Accumulate frame delta]-------------------
    pub fn update(&mut self) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_time).as_secs_f32();
        self.last_time = now;
        // Limit frame delta and total queued backlog to prevent catch-up bursts
        self.accumulator = (self.accumulator + elapsed.min(0.1)).min(0.25);
    }

    //------------[Reset accumulated physics time]-------------------
    pub fn reset_accumulator(&mut self) {
        // Clear queued physics time and sync clock without touching FPS tracking
        self.accumulator = 0.0;
        self.last_time = Instant::now();
    }

    //------------[Consume fixed physics tick]-------------------
    pub fn step(&mut self) -> bool {
        if self.accumulator >= self.fixed_dt {
            self.accumulator -= self.fixed_dt;
            true
        } else {
            false
        }
    }

    //------------[Get fixed delta time]-------------------
    pub fn dt(&self) -> f32 {
        self.fixed_dt
    }

    //------------[Set simulation frequency]-------------------
    pub fn set_hz(&mut self, fixed_hz: f32) {
        if fixed_hz > 0.0 && fixed_hz.is_finite() {
            self.fixed_dt = 1.0 / fixed_hz;
        }
    }

    //------------[Interpolation alpha factor]-------------------
    pub fn alpha(&self) -> f32 {
        (self.accumulator / self.fixed_dt).clamp(0.0, 1.0)
    }
}

pub struct FrameLimiter {
    target_fps: Option<u32>,
    next_deadline: Option<Instant>,
    sleep_margin: Duration,
}

impl Default for FrameLimiter {
    //------------[Default frame limiter]-------------------
    fn default() -> Self {
        Self::new()
    }
}

impl FrameLimiter {
    //------------[Create frame limiter with OS-tuned adaptive sleep margin]-------------------
    pub fn new() -> Self {
        Self {
            target_fps: None,
            next_deadline: None,
            sleep_margin: default_sleep_margin(),
        }
    }

    //------------[Update target FPS limit and clear schedule when limit changes]-------------------
    pub fn set_target_fps(&mut self, target_fps: Option<u32>) {
        let sanitized = target_fps.filter(|&fps| fps > 0);
        if self.target_fps != sanitized {
            self.target_fps = sanitized;
            self.next_deadline = None;
        }
    }

    //------------[Reset frame pacing deadline after focus changes or pauses]-------------------
    pub fn reset(&mut self) {
        self.next_deadline = None;
    }

    //------------[Wait accurately until next scheduled frame deadline]-------------------
    pub fn wait_remaining(&mut self, frame_start: Instant) {
        let Some(fps) = self.target_fps else {
            self.next_deadline = None;
            return;
        };

        let frame_duration = Duration::from_secs_f64(1.0 / fps as f64);
        let prev_deadline = self.next_deadline.unwrap_or(frame_start);
        let mut deadline = prev_deadline + frame_duration;

        // Drop stale schedule after OS pauses or window drags to avoid catch-up bursts
        let now = Instant::now();
        if now > deadline + frame_duration * 2 {
            deadline = now + frame_duration;
        }
        self.next_deadline = Some(deadline);

        // Sleep in safe chunks only when remaining time stays well above OS timer jitter
        loop {
            let current = Instant::now();
            if current >= deadline {
                return;
            }
            let remaining = deadline.saturating_duration_since(current);
            if let Some(sleep_req) = sleep_duration_before_spin(remaining, self.sleep_margin) {
                let before = Instant::now();
                std::thread::sleep(sleep_req);
                let actual = before.elapsed();
                let overshoot = actual.saturating_sub(sleep_req);
                self.sleep_margin = update_sleep_margin(self.sleep_margin, overshoot);
            } else {
                break;
            }
        }

        // Spin-wait the short final slice so high caps (e.g. 240/300 FPS) stay exact
        while Instant::now() < deadline {
            std::hint::spin_loop();
        }
    }
}
