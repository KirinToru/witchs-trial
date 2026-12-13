//! Core TMX and TSX XML parsing for dynamic tilesets, CSV layers, GID flags, and spawn markers.

use glam::Vec2;

pub const FLIP_H: u64 = 0x8000_0000;
pub const FLIP_V: u64 = 0x4000_0000;
pub const FLIP_D: u64 = 0x2000_0000;
pub const GID_MASK: u64 = 0x1FFF_FFFF;

// Parsed grid and image metadata from an external .tsx file or embedded <tileset> block
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsxMetadata {
    pub image_source: String,
    pub tile_width: u32,
    pub tile_height: u32,
    pub tile_count: u32,
    pub columns: u32,
    pub image_width: u32,
    pub image_height: u32,
}

impl TsxMetadata {
    //------------[Compute safe non-zero tileset grid dimensions (cols, rows)]-------------------
    pub fn grid_dimensions(&self) -> (f32, f32) {
        let tw = self.tile_width.max(1);
        let th = self.tile_height.max(1);

        let cols = if self.columns > 0 {
            self.columns
        } else if self.tile_width > 0 && self.image_width >= tw {
            self.image_width / tw
        } else {
            1
        }
        .max(1);

        let rows = if self.tile_height > 0 && self.image_height >= th {
            self.image_height / th
        } else if self.tile_count > 0 {
            self.tile_count.div_ceil(cols)
        } else {
            1
        }
        .max(1);

        (cols as f32, rows as f32)
    }
}

// Data-driven tileset declaration parsed from a TMX <tileset> element
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TilesetMapping {
    pub firstgid: u32,
    pub source: String,
    pub is_functional: bool,
    pub name: String,
    pub embedded_meta: Option<TsxMetadata>,
}

//------------[Check whether tileset source or name identifies technical ts_main tileset]-------------------
fn is_functional_tileset(source: &str, name: &str) -> bool {
    if name.trim().eq_ignore_ascii_case("ts_main") {
        return true;
    }
    let normalized = source.replace('\\', "/");
    let file_name = normalized.rsplit('/').next().unwrap_or("");
    let stem = file_name
        .strip_suffix(".tsx")
        .or_else(|| file_name.strip_suffix(".TSX"))
        .unwrap_or(file_name);
    stem.eq_ignore_ascii_case("ts_main")
}

//------------[Derive readable tileset name from XML name attribute or source filename]-------------------
pub(super) fn derive_tileset_name(source: &str, xml_name: Option<&str>) -> String {
    if let Some(name) = xml_name.map(str::trim).filter(|s| !s.is_empty()) {
        return name.to_string();
    }
    let normalized = source.replace('\\', "/");
    let file_name = normalized.rsplit('/').next().unwrap_or("unnamed");
    file_name
        .strip_suffix(".tsx")
        .or_else(|| file_name.strip_suffix(".TSX"))
        .unwrap_or(file_name)
        .to_string()
}

//------------[Extract name attribute strictly from opening <tileset> tag in TSX XML]-------------------
pub(super) fn extract_tsx_tileset_name(tsx_xml: &str) -> Option<&str> {
    let ts_start = find_next_element(tsx_xml, "tileset", 0)?;
    let ts_end = find_tag_end(tsx_xml, ts_start)?;
    extract_attribute(&tsx_xml[ts_start..ts_end], "name")
}

//------------[Resolve relative TMX/TSX path against base asset path into normalized assets key]-------------------
pub fn resolve_asset_relative_path(base_file: &str, relative: &str) -> String {
    let rel_norm = relative.trim().replace('\\', "/");
    let rel_clean = rel_norm.trim_start_matches("./");

    let mut owned: Vec<String> = Vec::new();
    // Start from parent directory of base_file unless relative path is already rooted at assets/
    if !rel_clean.starts_with("assets/") && !rel_clean.starts_with('/') {
        let base_norm = base_file.trim().replace('\\', "/");
        if let Some((parent, _)) = base_norm.rsplit_once('/') {
            for part in parent.split('/') {
                if !part.is_empty() && part != "." {
                    owned.push(part.to_string());
                }
            }
        }
    }

    for part in rel_clean.trim_start_matches('/').split('/') {
        match part {
            "" | "." => {}
            ".." => {
                owned.pop();
            }
            normal => owned.push(normal.to_string()),
        }
    }
    owned.join("/")
}

//------------[Parse TSX tileset and image attributes into TsxMetadata]-------------------
pub fn parse_tsx_metadata(tsx_xml: &str) -> Result<TsxMetadata, String> {
    let ts_start = find_next_element(tsx_xml, "tileset", 0)
        .ok_or_else(|| "Missing <tileset> element in TSX XML".to_string())?;
    let ts_end = find_tag_end(tsx_xml, ts_start)
        .ok_or_else(|| "Unterminated <tileset> tag in TSX XML".to_string())?;
    let ts_tag = &tsx_xml[ts_start..ts_end];

    let img_start = find_next_element(tsx_xml, "image", ts_end)
        .ok_or_else(|| "Missing <image> element in TSX XML".to_string())?;
    let img_end = find_tag_end(tsx_xml, img_start)
        .ok_or_else(|| "Unterminated <image> tag in TSX XML".to_string())?;
    let img_tag = &tsx_xml[img_start..img_end];

    let image_source = extract_attribute(img_tag, "source")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Missing source attribute on <image> in TSX XML".to_string())?
        .to_string();

    let parse_u32 = |tag: &str, attr: &str| -> u32 {
        extract_attribute(tag, attr)
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(0)
    };

    Ok(TsxMetadata {
        image_source,
        tile_width: parse_u32(ts_tag, "tilewidth"),
        tile_height: parse_u32(ts_tag, "tileheight"),
        tile_count: parse_u32(ts_tag, "tilecount"),
        columns: parse_u32(ts_tag, "columns"),
        image_width: parse_u32(img_tag, "width"),
        image_height: parse_u32(img_tag, "height"),
    })
}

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

//------------[Extract data-driven tileset declarations ordered by descending firstgid]-------------------
pub fn extract_tileset_mappings(xml: &str) -> Vec<TilesetMapping> {
    let mut mappings = Vec::new();
    let mut cursor = 0;

    while let Some(abs_start) = find_next_element(xml, "tileset", cursor) {
        let Some(tag_end) = find_tag_end(xml, abs_start) else {
            break;
        };
        let tag = &xml[abs_start..tag_end];
        let self_closing = tag.trim_end_matches('>').trim_end().ends_with('/');

        let firstgid = extract_attribute(tag, "firstgid")
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(1);
        let source = extract_attribute(tag, "source")
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        let xml_name = extract_attribute(tag, "name");
        let name = derive_tileset_name(&source, xml_name);
        let is_functional = is_functional_tileset(&source, &name);

        // Parse inline <image> metadata when a tileset is embedded directly in the TMX file
        let embedded_meta = if !self_closing {
            if let Some(close_rel) = xml[tag_end..].find("</tileset>") {
                let close_end = tag_end + close_rel + "</tileset>".len();
                cursor = close_end;
                if source.is_empty() {
                    parse_tsx_metadata(&xml[abs_start..close_end]).ok()
                } else {
                    None
                }
            } else {
                cursor = tag_end;
                None
            }
        } else {
            cursor = tag_end;
            None
        };

        mappings.push(TilesetMapping {
            firstgid,
            source,
            is_functional,
            name,
            embedded_meta,
        });
    }

    mappings.sort_by_key(|m| std::cmp::Reverse(m.firstgid));
    mappings
}

//------------[Resolve global tile GID into tileset mapping and local ID]-------------------
#[cfg(test)]
pub fn resolve_tile(gid: u32, mappings: &[TilesetMapping]) -> Option<(&TilesetMapping, u32)> {
    mappings
        .iter()
        .filter(|m| gid >= m.firstgid)
        .max_by_key(|m| m.firstgid)
        .map(|m| (m, gid - m.firstgid))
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
