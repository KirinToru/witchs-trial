//! Campaign level progression configuration parsed from assets/maps/levels.cfg.

use std::collections::HashMap;
use super::doors::normalize_map_path;

pub const LEVELS_CONFIG_PATH: &str = "assets/maps/levels.cfg";
pub const DEFAULT_START_MAP: &str = "assets/maps/demo.tmx";

// Campaign entry map and optional LevelExit progression links
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelConfig {
    start_map: String,
    next_maps: HashMap<String, String>,
}

impl Default for LevelConfig {
    //------------[Create default level configuration starting on demo.tmx]-------------------
    fn default() -> Self {
        Self {
            start_map: DEFAULT_START_MAP.to_string(),
            next_maps: HashMap::new(),
        }
    }
}

impl LevelConfig {
    //------------[Parse start and next.<map> entries from levels.cfg text]-------------------
    pub fn parse_from_str(content: &str) -> Self {
        let mut config = Self::default();

        for raw_line in content.lines() {
            // Strip # comments and skip blank lines
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((raw_key, raw_val)) = line.split_once('=') else {
                continue;
            };
            let key = raw_key.trim();
            let val = normalize_map_path(raw_val);
            if val.is_empty() {
                continue;
            }

            if key.eq_ignore_ascii_case("start") {
                config.start_map = val;
            } else if let Some(current_raw) = key
                .strip_prefix("next.")
                .or_else(|| key.strip_prefix("NEXT."))
            {
                let current_norm = normalize_map_path(current_raw);
                if !current_norm.is_empty() {
                    config.next_maps.insert(current_norm, val);
                }
            }
        }

        config
    }

    //------------[Load levels.cfg from disk or embedded bundle with safe default fallback]-------------------
    pub fn load_or_default() -> Self {
        match crate::engine::assets::load_string(LEVELS_CONFIG_PATH) {
            Ok(content) => Self::parse_from_str(&content),
            Err(err) => {
                log::warn!("Failed to load {}, using default start map: {}", LEVELS_CONFIG_PATH, err);
                Self::default()
            }
        }
    }

    //------------[Return normalized asset path of the campaign starting map]-------------------
    pub fn start_map(&self) -> String {
        self.start_map.clone()
    }

    //------------[Return optional next map path configured for a completed map]-------------------
    pub fn next_map_for(&self, current_map: &str) -> Option<String> {
        let normalized = normalize_map_path(current_map);
        self.next_maps.get(&normalized).cloned()
    }
}
