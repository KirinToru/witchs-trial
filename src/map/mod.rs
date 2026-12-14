//! Map loading, data-driven TSX tileset resolution, collider merging, and culled map rendering.

use std::path::Path;
use glam::Vec2;
use crate::engine::{PointLight, Texture, WgpuRenderer};
use crate::physics::AABB;

pub mod doors;
pub mod levels;
pub mod lights;
pub mod notes;
pub mod parser;

pub use doors::{DoorObject, extract_door_objects, normalize_map_path};
pub use levels::LevelConfig;
pub use lights::{
    DEFAULT_LIGHT_COLOR, DEFAULT_LIGHT_INTENSITY, DEFAULT_LIGHT_RADIUS, extract_light_objects,
};
pub use notes::{extract_note_objects, wrap_note_text};
pub use parser::{
    TilesetMapping, TsxMetadata, calc_tile_uv, decode_tile_gid, extract_all_layers,
    extract_attribute, extract_object_spawn, extract_tileset_mappings, parse_raw_csv_gids,
    parse_tsx_metadata, resolve_asset_relative_path,
};
// Re-exported for unit test suite (map::tests::test_dynamic_tileset_resolution)
#[cfg(test)]
pub use parser::resolve_tile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractiveKind {
    SpawnPoint,
    Checkpoint,
    LevelExit,
    Moon,
}

pub struct InteractiveTile {
    pub pos: Vec2,
    pub size: Vec2,
    pub kind: InteractiveKind,
    pub activated: bool,
}

// Runtime tileset entry resolved dynamically from TMX/TSX metadata and optional GPU texture
pub struct LoadedTileset {
    pub firstgid: u32,
    pub name: String,
    pub is_functional: bool,
    pub cols: f32,
    pub rows: f32,
    pub texture: Option<Texture>,
}

#[derive(Debug, Clone)]
pub struct TileVisual {
    pub pos: Vec2,
    pub rot_deg: f32,
    pub scale: Vec2,
    pub uv_min: Vec2,
    pub uv_max: Vec2,
    pub tileset_idx: usize,
}

#[derive(Debug, Clone)]
pub struct NoteObject {
    pub pos: Vec2,
    pub size: Vec2,
    pub title: String,
    pub text: String,
    pub visual: Option<TileVisual>,
}

//------------[Resolve global tile GID into loaded tileset index, metadata, and local ID]-------------------
pub fn resolve_loaded_tileset(
    gid: u32,
    tilesets: &[LoadedTileset],
) -> Option<(usize, &LoadedTileset, u32)> {
    tilesets
        .iter()
        .enumerate()
        .filter(|(_, ts)| gid >= ts.firstgid)
        .max_by_key(|(_, ts)| ts.firstgid)
        .map(|(idx, ts)| (idx, ts, gid - ts.firstgid))
}

//------------[Load TSX/embedded tileset metadata and optional GPU textures for a TMX map]-------------------
fn load_tilesets(
    map_path: &str,
    mappings: &[TilesetMapping],
    renderer: Option<&WgpuRenderer>,
) -> Result<Vec<LoadedTileset>, String> {
    let mut loaded = Vec::with_capacity(mappings.len());

    for mapping in mappings {
        let (meta, image_path, name): (TsxMetadata, String, String) = if !mapping.source.is_empty() {
            let tsx_path = resolve_asset_relative_path(map_path, &mapping.source);
            let tsx_xml = crate::engine::assets::load_string(&tsx_path)?;
            let meta = parse_tsx_metadata(&tsx_xml)?;
            let tsx_name = parser::extract_tsx_tileset_name(&tsx_xml);
            let name = parser::derive_tileset_name(&tsx_path, tsx_name);
            let image_path = resolve_asset_relative_path(&tsx_path, &meta.image_source);
            (meta, image_path, name)
        } else {
            let meta = mapping.embedded_meta.clone().ok_or_else(|| {
                format!(
                    "Embedded tileset '{}' (firstgid={}) in {} is missing <image> metadata",
                    mapping.name, mapping.firstgid, map_path
                )
            })?;
            let image_path = resolve_asset_relative_path(map_path, &meta.image_source);
            (meta, image_path, mapping.name.clone())
        };

        let (cols, rows) = meta.grid_dimensions();
        let texture = if let Some(r) = renderer {
            Some(Texture::from_file(
                &r.device,
                &r.queue,
                &image_path,
                &r.texture_bind_group_layout,
            )?)
        } else {
            None
        };

        let tileset = LoadedTileset {
            firstgid: mapping.firstgid,
            name,
            is_functional: mapping.is_functional,
            cols,
            rows,
            texture,
        };
        log::debug!(
            "Loaded tileset '{}' (firstgid={}, grid={}x{}, functional={})",
            tileset.name,
            tileset.firstgid,
            tileset.cols,
            tileset.rows,
            tileset.is_functional
        );
        loaded.push(tileset);
    }

    Ok(loaded)
}

// Temporary builder collecting decoded tile data across all CSV layers in TMX order
struct MapLayerBuilder {
    visuals: Vec<TileVisual>,
    solid_coords: Vec<(u32, u32)>,
    one_way_coords: Vec<(u32, u32)>,
    ice_coords: Vec<(u32, u32)>,
    void_colliders: Vec<AABB>,
    spike_colliders: Vec<AABB>,
    crate_spawns: Vec<Vec2>,
    cat_spawns: Vec<Vec2>,
    interactives: Vec<InteractiveTile>,
    lights: Vec<PointLight>,
    initial_spawn_pos: Vec2,
}

impl MapLayerBuilder {
    //------------[Create empty map layer accumulator]-------------------
    fn new() -> Self {
        Self {
            visuals: Vec::new(),
            solid_coords: Vec::new(),
            one_way_coords: Vec::new(),
            ice_coords: Vec::new(),
            void_colliders: Vec::new(),
            spike_colliders: Vec::new(),
            crate_spawns: Vec::new(),
            cat_spawns: Vec::new(),
            interactives: Vec::new(),
            lights: Vec::new(),
            initial_spawn_pos: Vec2::new(100.0, 100.0),
        }
    }

    //------------[Decode one CSV layer into visuals, colliders, and interactive markers]-------------------
    fn process_layer(
        &mut self,
        layer_csv: &str,
        width: u32,
        tile_size: f32,
        tilesets: &[LoadedTileset],
    ) {
        let raw_gids = parse_raw_csv_gids(layer_csv);
        let size = Vec2::splat(tile_size);

        for (idx, &raw) in raw_gids.iter().enumerate() {
            if raw == 0 {
                continue;
            }
            let (gid, rot_deg, scale) = decode_tile_gid(raw);
            let col = idx as u32 % width;
            let row = idx as u32 / width;
            let pos = Vec2::new(col as f32 * tile_size, row as f32 * tile_size);

            let Some((tileset_idx, ts, local_id)) = resolve_loaded_tileset(gid, tilesets) else {
                continue;
            };
            let (u0, u1, v0, v1) = calc_tile_uv(local_id, ts.cols, ts.rows);

            // Skip static visual only for collectible Moon and dynamic pushable box in ts_main
            if !(ts.is_functional && matches!(local_id, 1 | 10)) {
                self.visuals.push(TileVisual {
                    pos,
                    rot_deg,
                    scale,
                    uv_min: Vec2::new(u0, v0),
                    uv_max: Vec2::new(u1, v1),
                    tileset_idx,
                });
            }

            // Decode gameplay colliders and interactives strictly for functional ts_main tiles
            if !ts.is_functional {
                continue;
            }

            match local_id {
                0 => {
                    self.initial_spawn_pos = Vec2::new(pos.x, pos.y - 8.0);
                    self.interactives.push(InteractiveTile {
                        pos,
                        size,
                        kind: InteractiveKind::SpawnPoint,
                        activated: true,
                    });
                }
                1 => {
                    self.interactives.push(InteractiveTile {
                        pos,
                        size,
                        kind: InteractiveKind::Moon,
                        activated: false,
                    });
                }
                // Technical Cat NPC spawn marker (ts_main tile 2, hidden outside F3)
                2 => self.cat_spawns.push(pos),
                3 => {
                    self.interactives.push(InteractiveTile {
                        pos,
                        size,
                        kind: InteractiveKind::Checkpoint,
                        activated: false,
                    });
                }
                // Technical Door marker tile (ts_main tile 4, hidden outside F3; target comes from Class=door object)
                4 => {}
                5 => {
                    self.interactives.push(InteractiveTile {
                        pos,
                        size,
                        kind: InteractiveKind::LevelExit,
                        activated: false,
                    });
                }
                6 => {
                    // Technical light-bulb tile in ts_main emits a default warm 2D point light
                    self.lights.push(PointLight {
                        pos: pos + Vec2::splat(tile_size * 0.5),
                        radius: DEFAULT_LIGHT_RADIUS,
                        intensity: DEFAULT_LIGHT_INTENSITY,
                        color: DEFAULT_LIGHT_COLOR,
                    });
                }
                8 => self.solid_coords.push((col, row)),
                9 => self.one_way_coords.push((col, row)),
                10 => self.crate_spawns.push(pos),
                11 => {
                    // Ice tile acts as solid collider (preventing seams) and registers as ice
                    self.solid_coords.push((col, row));
                    self.ice_coords.push((col, row));
                }
                12 => {
                    self.void_colliders.push(AABB::from_pos_size(
                        pos + Vec2::splat(2.0),
                        size - Vec2::splat(4.0),
                    ));
                }
                13 => self
                    .spike_colliders
                    .push(calculate_spike_aabb(pos, rot_deg, scale)),
                _ => {}
            }
        }
    }
}

pub struct TmxMap {
    pub width: u32,
    pub height: u32,
    pub tile_size: f32,
    pub initial_spawn_pos: Vec2,
    pub visuals: Vec<TileVisual>,
    pub solid_colliders: Vec<AABB>,
    pub one_way_platforms: Vec<AABB>,
    pub ice_colliders: Vec<AABB>,
    pub void_colliders: Vec<AABB>,
    pub spike_colliders: Vec<AABB>,
    pub crate_spawns: Vec<Vec2>,
    pub cat_spawns: Vec<Vec2>,
    pub interactives: Vec<InteractiveTile>,
    pub notes: Vec<NoteObject>,
    pub doors: Vec<DoorObject>,
    pub lights: Vec<PointLight>,
    pub tilesets: Vec<LoadedTileset>,
}

impl TmxMap {
    //------------[Create minimal headless map for unit tests without GPU textures]-------------------
    #[cfg(test)]
    pub(crate) fn new_headless(
        width: u32,
        height: u32,
        tile_size: f32,
        initial_spawn_pos: Vec2,
        solid_colliders: Vec<AABB>,
        crate_spawns: Vec<Vec2>,
        interactives: Vec<InteractiveTile>,
    ) -> Self {
        Self {
            width,
            height,
            tile_size,
            initial_spawn_pos,
            visuals: Vec::new(),
            solid_colliders,
            one_way_platforms: Vec::new(),
            ice_colliders: Vec::new(),
            void_colliders: Vec::new(),
            spike_colliders: Vec::new(),
            crate_spawns,
            cat_spawns: Vec::new(),
            interactives,
            notes: Vec::new(),
            doors: Vec::new(),
            lights: Vec::new(),
            tilesets: Vec::new(),
        }
    }

    //------------[Load TMX map and TSX metadata with optional GPU texture uploads]-------------------
    fn load_internal(path_str: &str, renderer: Option<&WgpuRenderer>) -> Result<Self, String> {
        let content = crate::engine::assets::load_string(path_str)?;

        // Guard against zero or invalid dimensions to prevent division/modulo by zero
        let width = extract_attribute(&content, "width")
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|&w| w > 0)
            .unwrap_or(50);
        let height = extract_attribute(&content, "height")
            .and_then(|s| s.parse::<u32>().ok())
            .filter(|&h| h > 0)
            .unwrap_or(50);
        let tile_size = extract_attribute(&content, "tilewidth")
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|&t| t > 0.0 && t.is_finite())
            .unwrap_or(32.0);

        let tileset_mappings = extract_tileset_mappings(&content);
        let tilesets = load_tilesets(path_str, &tileset_mappings, renderer)?;
        let layers = extract_all_layers(&content);

        // Process layers strictly in TMX document order so visual stacking matches Tiled
        let mut builder = MapLayerBuilder::new();
        for (_layer_name, layer_csv) in &layers {
            builder.process_layer(layer_csv, width, tile_size, &tilesets);
        }

        let solid_colliders = merge_horizontal_colliders(&builder.solid_coords, tile_size);
        let one_way_platforms = merge_horizontal_colliders(&builder.one_way_coords, tile_size);
        let ice_colliders = merge_horizontal_colliders(&builder.ice_coords, tile_size);
        let notes = extract_note_objects(&content, tile_size, &tilesets);
        let doors = extract_door_objects(&content);
        // Append custom light objects from <objectgroup> layers alongside tile 6 lights
        let mut lights = builder.lights;
        lights.extend(extract_light_objects(&content, tile_size));

        // Fall back to object-group spawn marker if no SpawnPoint tile was placed
        if builder
            .interactives
            .iter()
            .all(|i| i.kind != InteractiveKind::SpawnPoint)
            && let Some(obj_spawn) = extract_object_spawn(&content)
        {
            builder.initial_spawn_pos = obj_spawn;
        }

        // Fall back to solid tile visuals if no decorative layer tiles were present
        if builder.visuals.is_empty()
            && !builder.solid_coords.is_empty()
            && let Some((main_idx, main_ts)) =
                tilesets.iter().enumerate().find(|(_, ts)| ts.is_functional)
        {
            let (u0, u1, v0, v1) = calc_tile_uv(8, main_ts.cols, main_ts.rows);
            for &(col, row) in &builder.solid_coords {
                builder.visuals.push(TileVisual {
                    pos: Vec2::new(col as f32 * tile_size, row as f32 * tile_size),
                    rot_deg: 0.0,
                    scale: Vec2::ONE,
                    uv_min: Vec2::new(u0, v0),
                    uv_max: Vec2::new(u1, v1),
                    tileset_idx: main_idx,
                });
            }
        }

        Ok(Self {
            width,
            height,
            tile_size,
            initial_spawn_pos: builder.initial_spawn_pos,
            visuals: builder.visuals,
            solid_colliders,
            one_way_platforms,
            ice_colliders,
            void_colliders: builder.void_colliders,
            spike_colliders: builder.spike_colliders,
            crate_spawns: builder.crate_spawns,
            cat_spawns: builder.cat_spawns,
            interactives: builder.interactives,
            notes,
            doors,
            lights,
            tilesets,
        })
    }

    //------------[Load TMX map from disk override or embedded bundle]-------------------
    pub fn load_from_file<P: AsRef<Path>>(
        path: P,
        renderer: &WgpuRenderer,
    ) -> Result<Self, String> {
        let path_str = path.as_ref().to_string_lossy();
        Self::load_internal(&path_str, Some(renderer))
    }

    //------------[Load TMX map and TSX metadata in headless mode for unit tests]-------------------
    #[cfg(test)]
    pub(crate) fn load_headless_from_file<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let path_str = path.as_ref().to_string_lossy();
        Self::load_internal(&path_str, None)
    }

    //------------[Return the functional ts_main tileset entry if loaded]-------------------
    pub fn functional_tileset(&self) -> Option<&LoadedTileset> {
        self.tilesets.iter().find(|ts| ts.is_functional)
    }

    //------------[Render visible map tiles and note visuals in TMX layer order]-------------------
    pub fn render(
        &self,
        renderer: &mut WgpuRenderer,
        cam_pos: Vec2,
        viewport: Vec2,
        show_debug_tiles: bool,
    ) {
        let view_box = AABB::from_pos_size(
            cam_pos - Vec2::splat(self.tile_size * 2.0),
            viewport + Vec2::splat(self.tile_size * 4.0),
        );
        let tile_vec = Vec2::splat(self.tile_size);

        // Draw tiles strictly in TMX layer order; hide functional ts_main outside F3 debug mode
        for tile in &self.visuals {
            let Some(ts) = self.tilesets.get(tile.tileset_idx) else {
                continue;
            };
            if ts.is_functional && !show_debug_tiles {
                continue;
            }
            if view_box.overlaps(&AABB::from_pos_size(tile.pos, tile_vec))
                && let Some(tex) = &ts.texture
            {
                let tint = if ts.is_functional {
                    [1.0, 1.0, 1.0, 0.85]
                } else {
                    [1.0, 1.0, 1.0, 1.0]
                };
                renderer.draw_texture_rect_rotated(
                    tile.pos,
                    tile_vec,
                    tile.rot_deg,
                    tile.scale,
                    tile.uv_min,
                    tile.uv_max,
                    tex.id,
                    &tex.bind_group,
                    tint,
                );
            }
        }

        // Render tile visuals placed on Tiled note objects
        for note in &self.notes {
            let Some(visual) = &note.visual else {
                continue;
            };
            let Some(ts) = self.tilesets.get(visual.tileset_idx) else {
                continue;
            };
            if ts.is_functional && !show_debug_tiles {
                continue;
            }
            if view_box.overlaps(&AABB::from_pos_size(note.pos, note.size))
                && let Some(tex) = &ts.texture
            {
                renderer.draw_texture_rect_rotated(
                    note.pos,
                    note.size,
                    visual.rot_deg,
                    visual.scale,
                    visual.uv_min,
                    visual.uv_max,
                    tex.id,
                    &tex.bind_group,
                    [1.0, 1.0, 1.0, 1.0],
                );
            }
        }
    }
}

//------------[Merge contiguous horizontal tile colliders into single AABBs]-------------------
pub fn merge_horizontal_colliders(tiles: &[(u32, u32)], tile_size: f32) -> Vec<AABB> {
    if tiles.is_empty() {
        return Vec::new();
    }
    let mut sorted = tiles.to_vec();
    sorted.sort_unstable_by_key(|&(col, row)| (row, col));
    sorted.dedup();

    let mut merged = Vec::new();
    let mut current_row = sorted[0].1;
    let mut start_col = sorted[0].0;
    let mut end_col = sorted[0].0;

    for &(col, row) in &sorted[1..] {
        if row == current_row && col == end_col + 1 {
            end_col = col;
        } else {
            let x = start_col as f32 * tile_size;
            let y = current_row as f32 * tile_size;
            let width = (end_col - start_col + 1) as f32 * tile_size;
            merged.push(AABB::from_pos_size(
                Vec2::new(x, y),
                Vec2::new(width, tile_size),
            ));
            current_row = row;
            start_col = col;
            end_col = col;
        }
    }

    let x = start_col as f32 * tile_size;
    let y = current_row as f32 * tile_size;
    let width = (end_col - start_col + 1) as f32 * tile_size;
    merged.push(AABB::from_pos_size(
        Vec2::new(x, y),
        Vec2::new(width, tile_size),
    ));

    merged
}

//------------[Calculate rotated spike collision AABB]-------------------
pub fn calculate_spike_aabb(pos: Vec2, rot_deg: f32, scale: Vec2) -> AABB {
    let corners = [
        Vec2::new(3.0, 16.0),
        Vec2::new(29.0, 16.0),
        Vec2::new(29.0, 32.0),
        Vec2::new(3.0, 32.0),
    ];
    let center = Vec2::new(16.0, 16.0);
    let rad = rot_deg.to_radians();
    let cos = rad.cos();
    let sin = rad.sin();

    let mut min = Vec2::new(f32::MAX, f32::MAX);
    let mut max = Vec2::new(f32::MIN, f32::MIN);

    for corner in corners {
        let centered = corner - center;
        let scaled = Vec2::new(centered.x * scale.x, centered.y * scale.y);
        let rotated = Vec2::new(
            scaled.x * cos - scaled.y * sin,
            scaled.x * sin + scaled.y * cos,
        );
        let transformed = rotated + center;
        min = min.min(transformed);
        max = max.max(transformed);
    }

    AABB::new(pos + min, pos + max)
}

#[cfg(test)]
mod tests;
