//! Tiled door object XML parsing for inter-room transitions and target map normalization.

use glam::Vec2;
use super::parser::{extract_attribute, find_next_element, find_tag_end};

// Interactive door placed in a TMX <objectgroup> connecting rooms or levels
#[derive(Debug, Clone, PartialEq)]
pub struct DoorObject {
    pub pos: Vec2,
    pub size: Vec2,
    pub door_id: String,
    pub target_map: String,
    pub target_door: String,
}

//------------[Normalize bare map filename or relative path into assets/maps/... key]-------------------
pub fn normalize_map_path(raw: &str) -> String {
    let trimmed = raw.trim().replace('\\', "/");
    let cleaned = trimmed.trim_start_matches("./");
    if cleaned.is_empty() {
        return String::new();
    }
    if cleaned.contains('/') {
        cleaned.to_string()
    } else {
        format!("assets/maps/{}", cleaned)
    }
}

//------------[Check whether a Tiled object represents an interactive door]-------------------
fn is_door_object(tag: &str) -> bool {
    for attr in ["class", "type"] {
        if let Some(val) = extract_attribute(tag, attr)
            && val.trim().eq_ignore_ascii_case("door")
        {
            return true;
        }
    }
    if let Some(name) = extract_attribute(tag, "name")
        && name.trim().to_ascii_lowercase().starts_with("door")
    {
        return true;
    }
    false
}

//------------[Extract door_id, target_map, and target_door properties from object body]-------------------
fn extract_door_properties(body: &str) -> (Option<String>, Option<String>, Option<String>) {
    let mut door_id = None;
    let mut target_map = None;
    let mut target_door = None;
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
            if prop_name.eq_ignore_ascii_case("door_id") && !trimmed.is_empty() {
                door_id = Some(trimmed.to_string());
            } else if prop_name.eq_ignore_ascii_case("target_map") && !trimmed.is_empty() {
                target_map = Some(normalize_map_path(trimmed));
            } else if prop_name.eq_ignore_ascii_case("target_door") && !trimmed.is_empty() {
                target_door = Some(trimmed.to_string());
            }
        }
    }

    (door_id, target_map, target_door)
}

//------------[Extract interactive door objects from TMX object groups]-------------------
pub fn extract_door_objects(tmx_xml: &str) -> Vec<DoorObject> {
    let default_size = 32.0;
    let mut doors = Vec::new();
    let mut cursor = 0;

    while let Some(obj_start) = find_next_element(tmx_xml, "object", cursor) {
        let Some(tag_end) = find_tag_end(tmx_xml, obj_start) else {
            break;
        };
        let open_tag = &tmx_xml[obj_start..tag_end];
        let self_closing = open_tag.trim_end_matches('>').trim_end().ends_with('/');

        let body = if self_closing {
            cursor = tag_end;
            ""
        } else if let Some(close_rel) = tmx_xml[tag_end..].find("</object>") {
            let close_abs = tag_end + close_rel;
            cursor = close_abs + "</object>".len();
            &tmx_xml[tag_end..close_abs]
        } else {
            cursor = tag_end;
            ""
        };

        if !is_door_object(open_tag) {
            continue;
        }

        let x = extract_attribute(open_tag, "x")
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(0.0);
        let y = extract_attribute(open_tag, "y")
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(0.0);
        let width = extract_attribute(open_tag, "width")
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|&w| w > 0.0)
            .unwrap_or(default_size);
        let height = extract_attribute(open_tag, "height")
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|&h| h > 0.0)
            .unwrap_or(default_size);
        let size = Vec2::new(width, height);

        let has_gid = extract_attribute(open_tag, "gid")
            .and_then(|s| s.parse::<u64>().ok())
            .is_some_and(|g| g > 0);
        // Tile Objects store bottom-left (x, y) in TMX; standard rectangles store top-left
        let pos = if has_gid {
            Vec2::new(x, y - height)
        } else {
            Vec2::new(x, y)
        };

        let (prop_id, prop_target_map, prop_target_door) = extract_door_properties(body);
        let fallback_name = extract_attribute(open_tag, "name")
            .map(str::trim)
            .unwrap_or("")
            .to_string();

        doors.push(DoorObject {
            pos,
            size,
            door_id: prop_id.unwrap_or(fallback_name),
            target_map: prop_target_map.unwrap_or_default(),
            target_door: prop_target_door.unwrap_or_default(),
        });
    }

    doors
}
