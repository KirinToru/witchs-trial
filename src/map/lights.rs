//! Tiled light object XML parsing and hex color decoding for 2D point lights.

use glam::Vec2;
use crate::engine::PointLight;
use super::parser::{extract_attribute, find_next_element, find_tag_end};

// Default warm torch/lamp point light values used for tile 6 and omitted custom properties
pub const DEFAULT_LIGHT_RADIUS: f32 = 120.0;
pub const DEFAULT_LIGHT_INTENSITY: f32 = 1.0;
pub const DEFAULT_LIGHT_COLOR: [f32; 3] = [1.0, 0.78, 0.48];

//------------[Parse #RRGGBB or Tiled #AARRGGBB hex color into normalized RGB]-------------------
pub fn parse_hex_color(raw: &str) -> Option<[f32; 3]> {
    let hex = raw.trim().trim_start_matches('#');
    let rgb_hex = match hex.len() {
        6 => hex,
        // Tiled color properties store alpha first as #AARRGGBB
        8 => &hex[2..8],
        _ => return None,
    };

    let r = u8::from_str_radix(&rgb_hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&rgb_hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&rgb_hex[4..6], 16).ok()?;
    Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0])
}

//------------[Check whether a Tiled object represents a 2D point light]-------------------
fn is_light_object(tag: &str) -> bool {
    for attr in ["type", "class"] {
        if let Some(val) = extract_attribute(tag, attr)
            && val.trim().eq_ignore_ascii_case("light")
        {
            return true;
        }
    }
    if let Some(name) = extract_attribute(tag, "name")
        && name.trim().to_ascii_lowercase().starts_with("light")
    {
        return true;
    }
    false
}

//------------[Read optional radius, intensity, and hex color properties from object body]-------------------
fn extract_light_properties(body: &str) -> (f32, f32, [f32; 3]) {
    let mut radius = DEFAULT_LIGHT_RADIUS;
    let mut intensity = DEFAULT_LIGHT_INTENSITY;
    let mut color = DEFAULT_LIGHT_COLOR;
    let mut cursor = 0;

    while let Some(prop_start) = find_next_element(body, "property", cursor) {
        let Some(prop_tag_end) = find_tag_end(body, prop_start) else {
            break;
        };
        let prop_tag = &body[prop_start..prop_tag_end];
        let self_closing = prop_tag.trim_end_matches('>').trim_end().ends_with('/');

        let raw_val = if let Some(val) = extract_attribute(prop_tag, "value") {
            cursor = prop_tag_end;
            Some(val)
        } else if !self_closing {
            if let Some(close_rel) = body[prop_tag_end..].find("</property>") {
                let close_abs = prop_tag_end + close_rel;
                cursor = close_abs + "</property>".len();
                Some(&body[prop_tag_end..close_abs])
            } else {
                cursor = prop_tag_end;
                None
            }
        } else {
            cursor = prop_tag_end;
            None
        };

        if let (Some(prop_name), Some(val)) = (extract_attribute(prop_tag, "name"), raw_val) {
            let trimmed = val.trim();
            if prop_name.eq_ignore_ascii_case("radius") {
                if let Ok(parsed) = trimmed.parse::<f32>()
                    && parsed.is_finite()
                {
                    radius = parsed.clamp(8.0, 1000.0);
                }
            } else if prop_name.eq_ignore_ascii_case("intensity") {
                if let Ok(parsed) = trimmed.parse::<f32>()
                    && parsed.is_finite()
                {
                    intensity = parsed.clamp(0.0, 3.0);
                }
            } else if prop_name.eq_ignore_ascii_case("color")
                && let Some(parsed) = parse_hex_color(trimmed)
            {
                color = parsed;
            }
        }
    }

    (radius, intensity, color)
}

//------------[Extract 2D point light objects from TMX object groups]-------------------
pub fn extract_light_objects(xml: &str, tile_size: f32) -> Vec<PointLight> {
    let default_tile = if tile_size > 0.0 { tile_size } else { 32.0 };
    let mut lights = Vec::new();
    let mut cursor = 0;

    while let Some(obj_start) = find_next_element(xml, "object", cursor) {
        let Some(tag_end) = find_tag_end(xml, obj_start) else {
            break;
        };
        let open_tag = &xml[obj_start..tag_end];
        let self_closing = open_tag.trim_end_matches('>').trim_end().ends_with('/');

        let body = if self_closing {
            cursor = tag_end;
            ""
        } else if let Some(close_rel) = xml[tag_end..].find("</object>") {
            let close_abs = tag_end + close_rel;
            cursor = close_abs + "</object>".len();
            &xml[tag_end..close_abs]
        } else {
            cursor = tag_end;
            ""
        };

        if !is_light_object(open_tag) {
            continue;
        }

        let x = extract_attribute(open_tag, "x")
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(0.0);
        let y = extract_attribute(open_tag, "y")
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(0.0);
        let has_gid = extract_attribute(open_tag, "gid")
            .and_then(|s| s.parse::<u64>().ok())
            .is_some_and(|g| g > 0);

        let fallback_dim = if has_gid { default_tile } else { 0.0 };
        let width = extract_attribute(open_tag, "width")
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(fallback_dim);
        let height = extract_attribute(open_tag, "height")
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(fallback_dim);

        // Tile Objects store bottom-left (x, y) in TMX; points and rectangles store top-left
        let pos = if has_gid {
            Vec2::new(x + width * 0.5, y - height * 0.5)
        } else {
            Vec2::new(x + width * 0.5, y + height * 0.5)
        };

        let (radius, intensity, color) = extract_light_properties(body);
        lights.push(PointLight {
            pos,
            radius,
            intensity,
            color,
        });
    }

    lights
}
