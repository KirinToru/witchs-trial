//! Data-driven player animation strips, alpha-based bounds analysis, and anim.cfg timings.

use crate::engine::{Texture, WgpuRenderer, assets};
use super::PlayerForm;
use super::state::{AnimStripId, PlayerState};

// Square pixel size of a single frame cell inside every animation strip PNG
pub const SPRITE_CELL_SIZE: u32 = 36;

// Opaque pixel bounds inside one 36x36 animation cell
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellBounds {
    pub min_x: u8,
    pub max_x: u8,
    pub max_y: u8,
    pub empty: bool,
}

impl CellBounds {
    //------------[Mirror horizontal bounds inside a square cell of cell_size pixels]-------------------
    pub fn mirrored_x(self, cell_size: u32) -> Self {
        if self.empty {
            return self;
        }
        let last = cell_size.saturating_sub(1).min(u8::MAX as u32) as u8;
        Self {
            min_x: last.saturating_sub(self.max_x),
            max_x: last.saturating_sub(self.min_x),
            max_y: self.max_y,
            empty: false,
        }
    }
}

// Automatically measured metadata for one horizontal animation strip
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimClipMeta {
    pub frame_count: usize,
    pub has_left_row: bool,
    pub right_bounds: Vec<CellBounds>,
    pub left_bounds: Vec<CellBounds>,
}

// GPU texture paired with its measured frame count and per-cell opaque bounds
pub struct AnimClip {
    pub texture: Texture,
    pub meta: AnimClipMeta,
}

//------------[Scan one square cell inside an RGBA buffer for opaque pixel bounds]-------------------
fn scan_cell_bounds(
    rgba: &[u8],
    img_width: u32,
    img_height: u32,
    origin_x: u32,
    origin_y: u32,
    cell_size: u32,
) -> CellBounds {
    let mut min_x = cell_size;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    let max_lx = cell_size.min(img_width.saturating_sub(origin_x));
    let max_ly = cell_size.min(img_height.saturating_sub(origin_y));

    for ly in 0..max_ly {
        let py = origin_y + ly;
        for lx in 0..max_lx {
            let px = origin_x + lx;
            let alpha_idx = ((py * img_width + px) * 4 + 3) as usize;
            if rgba.get(alpha_idx).copied().unwrap_or(0) > 0 {
                if !found || lx < min_x {
                    min_x = lx;
                }
                if !found || lx > max_x {
                    max_x = lx;
                }
                if !found || ly > max_y {
                    max_y = ly;
                }
                found = true;
            }
        }
    }

    if found {
        CellBounds {
            min_x: min_x.min(u8::MAX as u32) as u8,
            max_x: max_x.min(u8::MAX as u32) as u8,
            max_y: max_y.min(u8::MAX as u32) as u8,
            empty: false,
        }
    } else {
        let last = cell_size.saturating_sub(1).min(u8::MAX as u32) as u8;
        CellBounds {
            min_x: 0,
            max_x: last,
            max_y: last,
            empty: true,
        }
    }
}

//------------[Measure frame count, left-row presence, and per-cell alpha bounds from RGBA strip]-------------------
pub(crate) fn analyze_strip_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    cell_size: u32,
) -> AnimClipMeta {
    let safe_cell = cell_size.max(1);
    let frame_count = (width / safe_cell).max(1) as usize;
    let has_left_row = height >= safe_cell * 2;

    let mut right_bounds = Vec::with_capacity(frame_count);
    for frame in 0..frame_count {
        let origin_x = frame as u32 * safe_cell;
        right_bounds.push(scan_cell_bounds(rgba, width, height, origin_x, 0, safe_cell));
    }

    let mut left_bounds = Vec::new();
    if has_left_row {
        left_bounds.reserve(frame_count);
        for frame in 0..frame_count {
            let origin_x = frame as u32 * safe_cell;
            left_bounds.push(scan_cell_bounds(
                rgba,
                width,
                height,
                origin_x,
                safe_cell,
                safe_cell,
            ));
        }
    }

    AnimClipMeta {
        frame_count,
        has_left_row,
        right_bounds,
        left_bounds,
    }
}

// Per-state frame durations parsed from anim.cfg (in seconds)
#[derive(Debug, Clone, PartialEq)]
pub struct AnimTimings {
    durations: [Vec<f32>; PlayerState::COUNT],
}

impl Default for AnimTimings {
    //------------[Create default animation frame timings matching assets/player/witch/anim.cfg]-------------------
    fn default() -> Self {
        Self {
            durations: [
                vec![2.40, 0.15],   // Idle
                vec![0.11],         // Walk
                vec![0.048],        // Run
                vec![0.12],         // Push
                vec![0.06],         // JumpPrep
                vec![0.11],         // Jump
                vec![0.11],         // Fall
                vec![0.15],         // WallSlide
                vec![0.075, 0.075], // DashFreeze
                vec![0.10],         // Dash
            ],
        }
    }
}

impl AnimTimings {
    //------------[Parse anim.cfg key=value timing overrides with safe validation and clamping]-------------------
    pub fn parse_from_str(content: &str) -> Self {
        let mut timings = Self::default();

        for raw_line in content.lines() {
            // Strip # comments and skip blank lines
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((raw_key, raw_vals)) = line.split_once('=') else {
                continue;
            };
            let state = match raw_key.trim().to_ascii_lowercase().as_str() {
                "idle" => PlayerState::Idle,
                "walk" => PlayerState::Walk,
                "run" => PlayerState::Run,
                "push" => PlayerState::Push,
                // Accept both current filename keys (crouch/slide) and legacy aliases (jumpprep/wallslide)
                "crouch" | "jumpprep" => PlayerState::JumpPrep,
                "jump" => PlayerState::Jump,
                "fall" => PlayerState::Fall,
                "slide" | "wallslide" => PlayerState::WallSlide,
                "dash_freeze" => PlayerState::DashFreeze,
                "dash" => PlayerState::Dash,
                _ => continue,
            };

            // Keep only finite positive durations clamped to a safe 0.01..=10.0s range
            let parsed: Vec<f32> = raw_vals
                .split(',')
                .filter_map(|token| token.trim().parse::<f32>().ok())
                .filter(|&val| val.is_finite() && val > 0.0)
                .map(|val| val.clamp(0.01, 10.0))
                .collect();

            if !parsed.is_empty() {
                timings.durations[state as usize] = parsed;
            }
        }

        timings
    }

    //------------[Get duration for state and frame, repeating last value for longer strips]-------------------
    pub fn frame_duration(&self, state: PlayerState, frame: usize) -> f32 {
        let list = &self.durations[state as usize];
        list.get(frame)
            .copied()
            .or_else(|| list.last().copied())
            .unwrap_or(0.1)
    }
}

// Complete set of Witch animation clips, optional Beast overrides, and parsed timings
pub struct PlayerSpriteSet {
    witch_clips: [AnimClip; AnimStripId::COUNT],
    beast_clips: [Option<AnimClip>; AnimStripId::COUNT],
    pub witch_timings: AnimTimings,
    pub beast_timings: AnimTimings,
}

impl PlayerSpriteSet {
    //------------[Decode PNG strip once, measure alpha bounds, and upload GPU texture]-------------------
    fn load_clip(path: &str, renderer: &WgpuRenderer) -> Result<AnimClip, String> {
        let bytes = assets::load_bytes(path)?;
        let img = image::load_from_memory(&bytes)
            .map_err(|e| format!("Failed to decode animation strip {}: {}", path, e))?;
        let rgba = img.to_rgba8();
        let (width, height) = (img.width(), img.height());
        let meta = analyze_strip_rgba(&rgba, width, height, SPRITE_CELL_SIZE);
        let texture = Texture::from_rgba(
            &renderer.device,
            &renderer.queue,
            width,
            height,
            &rgba,
            &renderer.texture_bind_group_layout,
        );
        Ok(AnimClip { texture, meta })
    }

    //------------[Load all Witch strips, optional Beast overrides, and anim.cfg timings]-------------------
    pub fn load(renderer: &WgpuRenderer) -> Result<Self, String> {
        let mut witch_vec = Vec::with_capacity(AnimStripId::COUNT);
        for strip in AnimStripId::ALL {
            let path = format!("assets/player/witch/{}", strip.file_name());
            witch_vec.push(Self::load_clip(&path, renderer)?);
        }
        let witch_clips: [AnimClip; AnimStripId::COUNT] = witch_vec
            .try_into()
            .map_err(|_| "Unexpected Witch animation clip count".to_string())?;

        // Beast clips are optional; missing files silently fall back to tinted Witch strips
        let beast_clips: [Option<AnimClip>; AnimStripId::COUNT] = AnimStripId::ALL.map(|strip| {
            let path = format!("assets/player/beast/{}", strip.file_name());
            Self::load_clip(&path, renderer).ok()
        });

        let witch_timings = match assets::load_string("assets/player/witch/anim.cfg") {
            Ok(text) => AnimTimings::parse_from_str(&text),
            Err(err) => {
                log::warn!("Missing assets/player/witch/anim.cfg, using defaults: {}", err);
                AnimTimings::default()
            }
        };

        let beast_timings = match assets::load_string("assets/player/beast/anim.cfg") {
            Ok(text) => AnimTimings::parse_from_str(&text),
            Err(_) => witch_timings.clone(),
        };

        Ok(Self {
            witch_clips,
            beast_clips,
            witch_timings,
            beast_timings,
        })
    }

    //------------[Resolve active animation clip and report whether a dedicated Beast strip is used]-------------------
    pub fn resolve_clip(&self, form: PlayerForm, state: PlayerState) -> (&AnimClip, bool) {
        let idx = state.strip_id() as usize;
        if form == PlayerForm::Beast
            && let Some(beast_clip) = &self.beast_clips[idx]
        {
            return (beast_clip, true);
        }
        (&self.witch_clips[idx], false)
    }

    //------------[Get active animation timings table for current player form]-------------------
    pub fn timings_for(&self, form: PlayerForm) -> &AnimTimings {
        match form {
            PlayerForm::Beast => &self.beast_timings,
            PlayerForm::Witch => &self.witch_timings,
        }
    }
}
