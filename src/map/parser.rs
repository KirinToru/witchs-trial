//! Core TMX XML parsing for tilesets, CSV layers, GID flags, and spawn markers.

use glam::Vec2;
use super::{TilesetKind, TilesetMapping};

pub const FLIP_H: u64 = 0x8000_0000;
pub const FLIP_V: u64 = 0x4000_0000;
pub const FLIP_D: u64 = 0x2000_0000;
pub const GID_MASK: u64 = 0x1FFF_FFFF;

//------------[Compute subtile UV coordinates with safe grid guard]-------------------
pub fn calc_tile_uv(local_id: u32, cols: f32, rows: f32) -> (f32, f32, f32, f32) {
    let safe_cols = cols.max(1.0);
    let safe_rows = rows.max(1.0);
    let col = (local_id as f32 % safe_cols).floor();
    let row = (local_id as f32 / safe_cols).floor();
    (
        col / safe_cols,
        (col + 1.0) / safe_cols,
        row / safe_rows,
        (row + 1.0) / safe_rows,
    )
}

//------------[Decode tile GID and Tiled rotation/flip flags]-------------------
pub fn decode_tile_gid(raw: u64) -> (u32, f32, Vec2) {
    let flip_h = (raw & FLIP_H) != 0;
    let flip_v = (raw & FLIP_V) != 0;
    let flip_d = (raw & FLIP_D) != 0;
    let gid = (raw & GID_MASK) as u32;

    let (rot_deg, sx, sy) = match (flip_d, flip_h, flip_v) {
        (false, false, false) => (0.0, 1.0, 1.0),
        (false, true, false) => (0.0, -1.0, 1.0),
        (false, false, true) => (0.0, 1.0, -1.0),
        (false, true, true) => (180.0, 1.0, 1.0),
        (true, false, false) => (270.0, -1.0, 1.0),
        (true, true, false) => (90.0, 1.0, 1.0),
        (true, false, true) => (270.0, 1.0, 1.0),
        (true, true, true) => (90.0, -1.0, 1.0),
    };

    (gid, rot_deg, Vec2::new(sx, sy))
}

//------------[Extract named attribute value from an XML string]-------------------
pub fn extract_attribute<'a>(xml: &'a str, attr: &str) -> Option<&'a str> {
    let mut cursor = 0;
    while let Some(idx) = xml[cursor..].find(attr) {
        let abs_start = cursor + idx;
        let at_boundary = abs_start == 0
            || xml[..abs_start]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_whitespace());
        let after_attr = abs_start + attr.len();
        if at_boundary && xml[after_attr..].starts_with("=\"") {
            let val_start = after_attr + 2;
            let val_end = xml[val_start..].find('\"')? + val_start;
            return Some(&xml[val_start..val_end]);
        }
        cursor = after_attr;
    }
    None
}

//------------[Extract dynamic tileset mappings ordered by descending firstgid]-------------------
pub fn extract_tileset_mappings(xml: &str) -> Vec<TilesetMapping> {
    let mut mappings = Vec::new();
    let mut cursor = 0;
    while let Some(idx) = xml[cursor..].find("<tileset") {
        let abs_start = cursor + idx;
        let Some(e) = xml[abs_start..].find('>') else {
            break;
        };
        let tag_end = abs_start + e + 1;
        let tag = &xml[abs_start..tag_end];
        let firstgid = extract_attribute(tag, "firstgid")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(1);
        let source_or_name = extract_attribute(tag, "source")
            .or_else(|| extract_attribute(tag, "name"))
            .unwrap_or_default()
            .to_lowercase();

        let (kind, cols, rows) = if source_or_name.contains("bricks") {
            (TilesetKind::Bricks, 3.0, 2.0)
        } else if source_or_name.contains("proto") {
            (TilesetKind::Prototype, 8.0, 4.0)
        } else {
            (TilesetKind::Main, 8.0, 8.0)
        };

        mappings.push(TilesetMapping {
            firstgid,
            kind,
            cols,
            rows,
        });
        cursor = tag_end;
    }

    if mappings.is_empty() {
        // Fallback default mappings for minimal synthetic test maps
        mappings.push(TilesetMapping {
            firstgid: 1,
            kind: TilesetKind::Bricks,
            cols: 3.0,
            rows: 2.0,
        });
        mappings.push(TilesetMapping {
            firstgid: 7,
            kind: TilesetKind::Prototype,
            cols: 8.0,
            rows: 4.0,
        });
        mappings.push(TilesetMapping {
            firstgid: 39,
            kind: TilesetKind::Main,
            cols: 8.0,
            rows: 8.0,
        });
    }

    mappings.sort_by_key(|a| std::cmp::Reverse(a.firstgid));
    mappings
}

//------------[Resolve global tile GID into tileset mapping and local ID]-------------------
pub fn resolve_tile(gid: u32, mappings: &[TilesetMapping]) -> Option<(&TilesetMapping, u32)> {
    for mapping in mappings {
        if gid >= mapping.firstgid {
            return Some((mapping, gid - mapping.firstgid));
        }
    }
    None
}

//------------[Extract ordered CSV tile layers from TMX XML]-------------------
pub fn extract_all_layers(xml: &str) -> Vec<(String, String)> {
    let mut layers = Vec::new();
    let mut cursor = 0;
    while let Some(layer_idx) = xml[cursor..].find("<layer") {
        let abs_layer = cursor + layer_idx;
        let Some(e) = xml[abs_layer..].find("</layer>") else {
            break;
        };
        let layer_end = abs_layer + e + "</layer>".len();
        let layer_chunk = &xml[abs_layer..layer_end];
        let name = extract_attribute(layer_chunk, "name")
            .unwrap_or("unnamed")
            .to_string();

        if let Some(data_start_rel) = layer_chunk.find("<data")
            && let Some(data_open_rel) = layer_chunk[data_start_rel..].find('>')
        {
            let abs_data_open = data_start_rel + data_open_rel + 1;
            if let Some(data_close_rel) = layer_chunk[abs_data_open..].find("</data>") {
                let abs_data_close = abs_data_open + data_close_rel;
                let data_csv = layer_chunk[abs_data_open..abs_data_close]
                    .trim()
                    .to_string();
                layers.push((name, data_csv));
            }
        }
        cursor = layer_end;
    }
    layers
}

//------------[Extract fallback spawn position from Tiled object groups]-------------------
pub fn extract_object_spawn(xml: &str) -> Option<Vec2> {
    let mut cursor = 0;
    while let Some(idx) = xml[cursor..].find("<object") {
        let abs_start = cursor + idx;
        let Some(e) = xml[abs_start..].find('>') else {
            break;
        };
        let tag_end = abs_start + e + 1;
        let tag = &xml[abs_start..tag_end];
        let name = extract_attribute(tag, "name")
            .unwrap_or_default()
            .to_lowercase();
        if name.contains("spawn") || name.contains("start") {
            let x = extract_attribute(tag, "x").and_then(|s| s.parse::<f32>().ok())?;
            let y = extract_attribute(tag, "y").and_then(|s| s.parse::<f32>().ok())?;
            return Some(Vec2::new(x, y));
        }
        cursor = tag_end;
    }
    None
}

//------------[Parse comma-separated raw GID integers from CSV layer data]-------------------
pub fn parse_raw_csv_gids(csv: &str) -> Vec<u64> {
    csv.split(',')
        .filter_map(|s| {
            let clean = s.trim();
            if clean.is_empty() {
                None
            } else {
                clean.parse::<u64>().ok()
            }
        })
        .collect()
}

//------------[Find next exact XML start tag ignoring longer tag prefixes]-------------------
pub(super) fn find_next_element(xml: &str, tag_name: &str, mut cursor: usize) -> Option<usize> {
    let pattern = format!("<{}", tag_name);
    while let Some(rel) = xml[cursor..].find(&pattern) {
        let abs = cursor + rel;
        let after = abs + pattern.len();
        let next_byte = xml.as_bytes().get(after).copied();
        // Ensure <object does not match <objectgroup and <property does not match <properties
        if matches!(next_byte, Some(b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/')) {
            return Some(abs);
        }
        cursor = after;
    }
    None
}

//------------[Find closing bracket of an XML opening tag outside quotes]-------------------
pub(super) fn find_tag_end(xml: &str, start: usize) -> Option<usize> {
    let mut in_quotes = false;
    for (offset, ch) in xml[start..].char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '>' if !in_quotes => return Some(start + offset + 1),
            _ => {}
        }
    }
    None
}
