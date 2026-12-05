//! Tiled note object XML parsing, entity decoding, and line-wrapping helpers.

use glam::Vec2;
use super::parser::{calc_tile_uv, decode_tile_gid, extract_attribute, resolve_tile};
use super::{NoteObject, TileVisual, TilesetMapping};

//------------[Find next exact XML start tag ignoring longer tag prefixes]-------------------
fn find_next_element(xml: &str, tag_name: &str, mut cursor: usize) -> Option<usize> {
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
fn find_tag_end(xml: &str, start: usize) -> Option<usize> {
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

//------------[Decode XML character entities and escaped newline tokens]-------------------
fn decode_xml_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let rest = &raw[i..];
        let decoded = if rest.starts_with("\r\n") {
            Some((Some('\n'), 2))
        } else if rest.starts_with("&#13;&#10;") {
            Some((Some('\n'), 10))
        } else if rest.starts_with("&#10;") {
            Some((Some('\n'), 5))
        } else if rest.starts_with("&#13;") {
            Some((None, 5))
        } else if rest.starts_with("&quot;") {
            Some((Some('"'), 6))
        } else if rest.starts_with("&apos;") {
            Some((Some('\''), 6))
        } else if rest.starts_with("&lt;") {
            Some((Some('<'), 4))
        } else if rest.starts_with("&gt;") {
            Some((Some('>'), 4))
        } else if rest.starts_with("&amp;") {
            Some((Some('&'), 5))
        } else if rest.starts_with("\\r\\n") {
            Some((Some('\n'), 4))
        } else if rest.starts_with("\\n") {
            Some((Some('\n'), 2))
        } else {
            None
        };

        if let Some((ch_opt, skip)) = decoded {
            if let Some(ch) = ch_opt {
                out.push(ch);
            }
            i += skip;
        } else if let Some(ch) = rest.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

//------------[Extract title and text properties from an object XML body]-------------------
fn extract_note_properties(body: &str) -> (Option<String>, Option<String>) {
    let mut title = None;
    let mut text = None;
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
            let decoded = decode_xml_text(val);
            if prop_name.eq_ignore_ascii_case("title") {
                title = Some(decoded);
            } else if prop_name.eq_ignore_ascii_case("text") {
                text = Some(decoded);
            }
        }
    }

    (title, text)
}

//------------[Check whether a Tiled object represents an interactive note]-------------------
fn is_note_object(tag: &str, has_text_prop: bool) -> bool {
    if has_text_prop {
        return true;
    }
    for attr in ["type", "class"] {
        if let Some(val) = extract_attribute(tag, attr) {
            let trimmed = val.trim();
            if trimmed.eq_ignore_ascii_case("note")
                || trimmed.eq_ignore_ascii_case("sign")
                || trimmed.eq_ignore_ascii_case("instruction")
            {
                return true;
            }
        }
    }
    if let Some(name) = extract_attribute(tag, "name") {
        let lower = name.trim().to_ascii_lowercase();
        if lower.starts_with("note") || lower.starts_with("sign") {
            return true;
        }
    }
    false
}

//------------[Extract interactive note objects from TMX object groups]-------------------
pub fn extract_note_objects(
    xml: &str,
    tile_size: f32,
    tileset_mappings: &[TilesetMapping],
) -> Vec<NoteObject> {
    let default_size = if tile_size > 0.0 { tile_size } else { 32.0 };
    let mut notes = Vec::new();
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

        let (title_opt, text_opt) = extract_note_properties(body);
        if !is_note_object(open_tag, text_opt.is_some()) {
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
            .unwrap_or(default_size);
        let height = extract_attribute(open_tag, "height")
            .and_then(|s| s.parse::<f32>().ok())
            .unwrap_or(default_size);
        let size = Vec2::new(width, height);

        let raw_gid = extract_attribute(open_tag, "gid").and_then(|s| s.parse::<u64>().ok());
        // Tile Objects store bottom-left (x, y) in TMX; regular rectangles store top-left
        let (pos, visual) = if let Some(raw) = raw_gid.filter(|&g| g > 0) {
            let top_left = Vec2::new(x, y - height);
            let (gid, rot_deg, scale) = decode_tile_gid(raw);
            let tile_visual = resolve_tile(gid, tileset_mappings).map(|(mapping, local_id)| {
                let (u0, u1, v0, v1) = calc_tile_uv(local_id, mapping.cols, mapping.rows);
                TileVisual {
                    pos: top_left,
                    rot_deg,
                    scale,
                    uv_min: Vec2::new(u0, v0),
                    uv_max: Vec2::new(u1, v1),
                    tileset: mapping.kind,
                }
            });
            (top_left, tile_visual)
        } else {
            (Vec2::new(x, y), None)
        };

        notes.push(NoteObject {
            pos,
            size,
            title: title_opt.unwrap_or_default(),
            text: text_opt.unwrap_or_default(),
            visual,
        });
    }

    notes
}

//------------[Wrap note text across manual newlines and word boundaries]-------------------
pub fn wrap_note_text(text: &str, max_chars_per_line: usize) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    let limit = max_chars_per_line.max(1);
    let mut lines = Vec::new();

    for raw_para in text.split('\n') {
        let para = raw_para.trim_end_matches('\r');
        if para.trim().is_empty() {
            lines.push(String::new());
            continue;
        }

        let mut current = String::new();
        let mut current_len = 0usize;

        for word in para.split_whitespace() {
            let word_len = word.chars().count();
            if word_len > limit {
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                    current_len = 0;
                }
                // Split extra-long words cleanly at exact character limits
                let mut chunk = String::new();
                let mut chunk_len = 0usize;
                for ch in word.chars() {
                    chunk.push(ch);
                    chunk_len += 1;
                    if chunk_len == limit {
                        lines.push(std::mem::take(&mut chunk));
                        chunk_len = 0;
                    }
                }
                if !chunk.is_empty() {
                    current = chunk;
                    current_len = chunk_len;
                }
            } else if current.is_empty() {
                current.push_str(word);
                current_len = word_len;
            } else if current_len + 1 + word_len <= limit {
                current.push(' ');
                current.push_str(word);
                current_len += 1 + word_len;
            } else {
                lines.push(std::mem::take(&mut current));
                current.push_str(word);
                current_len = word_len;
            }
        }

        if !current.is_empty() {
            lines.push(current);
        }
    }

    lines
}
