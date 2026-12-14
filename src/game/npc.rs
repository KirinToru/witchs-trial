//! Animated Cat NPC entity, cat_lines.cfg parser, and pure-Rust speech selector.

use glam::Vec2;
use crate::engine::{Texture, WgpuRenderer, assets};

pub const CAT_CELL_SIZE: u32 = 32;
pub const CAT_ANIM_FRAME_DURATION: f32 = 0.14;
pub const CAT_SPEECH_DURATION: f32 = 1.8;
pub const CAT_INTERACT_RADIUS: f32 = 36.0;
pub const CAT_LINES_PATH: &str = "assets/npc/cat_lines.cfg";
pub const CAT_SPRITE_PATH: &str = "assets/npc/ss_cat.png";

// Loaded horizontal spritesheet texture and auto-detected frame count for CatNpc
pub struct CatSpriteSheet {
    pub texture: Texture,
    pub frame_count: usize,
}

// Non-colliding animated cat NPC with ephemeral floating speech text
#[derive(Debug, Clone)]
pub struct CatNpc {
    pub pos: Vec2,
    pub size: Vec2,
    pub anim_timer: f32,
    pub anim_frame: usize,
    pub speech_text: Option<String>,
    pub speech_timer: f32,
    pub speech_duration: f32,
    pub last_line_idx: Option<usize>,
}

//------------[Advance lightweight pure-Rust xorshift64 pseudo-random state]-------------------
pub(crate) fn xorshift64(state: &mut u64) -> u64 {
    let mut x = if *state == 0 {
        0x9E37_79B9_7F4A_7C15
    } else {
        *state
    };
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *state = x;
    x
}

//------------[Parse non-empty ASCII speech lines from cat_lines.cfg text]-------------------
pub fn parse_cat_lines(content: &str) -> Vec<String> {
    let lines: Vec<String> = content
        .lines()
        .map(|raw| raw.split('#').next().unwrap_or("").trim())
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect();

    if lines.is_empty() {
        vec!["Meow".to_string()]
    } else {
        lines
    }
}

//------------[Load Cat NPC speech lines from disk override or embedded bundle]-------------------
pub fn load_cat_lines() -> Vec<String> {
    match assets::load_string(CAT_LINES_PATH) {
        Ok(content) => parse_cat_lines(&content),
        Err(err) => {
            log::warn!("Missing {}, falling back to default Meow line: {}", CAT_LINES_PATH, err);
            vec!["Meow".to_string()]
        }
    }
}

//------------[Load optional ss_cat.png horizontal spritesheet and detect frame count]-------------------
pub fn load_optional_cat_sprite(renderer: &WgpuRenderer) -> Option<CatSpriteSheet> {
    let bytes = assets::load_bytes(CAT_SPRITE_PATH).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let rgba = img.to_rgba8();
    let (width, height) = (img.width(), img.height());
    let frame_count = (width / CAT_CELL_SIZE).max(1) as usize;
    let texture = Texture::from_rgba(
        &renderer.device,
        &renderer.queue,
        width,
        height,
        &rgba,
        &renderer.texture_bind_group_layout,
    );
    Some(CatSpriteSheet {
        texture,
        frame_count,
    })
}

impl CatNpc {
    //------------[Create animated CatNpc at world tile position]-------------------
    pub fn new(pos: Vec2) -> Self {
        Self {
            pos,
            size: Vec2::splat(CAT_CELL_SIZE as f32),
            anim_timer: 0.0,
            anim_frame: 0,
            speech_text: None,
            speech_timer: 0.0,
            speech_duration: CAT_SPEECH_DURATION,
            last_line_idx: None,
        }
    }

    //------------[Advance looping animation frames and active speech fade timer]-------------------
    pub fn update(&mut self, dt: f32, frame_count: usize) {
        let safe_frames = frame_count.max(1);
        self.anim_timer += dt;
        while self.anim_timer >= CAT_ANIM_FRAME_DURATION {
            self.anim_timer -= CAT_ANIM_FRAME_DURATION;
            self.anim_frame = (self.anim_frame + 1) % safe_frames;
        }

        if self.speech_timer > 0.0 {
            self.speech_timer = (self.speech_timer - dt).max(0.0);
            if self.speech_timer <= 0.0 {
                self.speech_text = None;
            }
        }
    }

    //------------[Pick a random speech line without repeating the previous line immediately]-------------------
    pub fn speak_random(&mut self, lines: &[String], rng_state: &mut u64) {
        if lines.is_empty() {
            return;
        }
        let next_idx = if lines.len() == 1 {
            0
        } else if let Some(prev) = self.last_line_idx.filter(|&i| i < lines.len()) {
            // Sample uniformly from remaining (len - 1) indices so back-to-back repeats are impossible
            let raw = (xorshift64(rng_state) as usize) % (lines.len() - 1);
            if raw >= prev { raw + 1 } else { raw }
        } else {
            (xorshift64(rng_state) as usize) % lines.len()
        };

        self.last_line_idx = Some(next_idx);
        self.speech_text = Some(lines[next_idx].clone());
        self.speech_timer = self.speech_duration;
    }
}
