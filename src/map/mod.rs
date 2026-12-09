//! Map loading, dynamic tileset resolution, collider merging, and culled map rendering.

use std::path::Path;
use glam::Vec2;
use crate::engine::{PointLight, Texture, WgpuRenderer};
use crate::physics::AABB;

pub mod lights;
pub mod notes;
pub mod parser;

pub use lights::{
    DEFAULT_LIGHT_COLOR, DEFAULT_LIGHT_INTENSITY, DEFAULT_LIGHT_RADIUS, extract_light_objects,
};
pub use notes::{extract_note_objects, wrap_note_text};
pub use parser::{
    calc_tile_uv, decode_tile_gid, extract_all_layers, extract_attribute, extract_object_spawn,
    extract_tileset_mappings, parse_raw_csv_gids, resolve_tile,
};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TilesetKind {
    Bricks,
    Prototype,
    Main,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TilesetMapping {
    pub firstgid: u32,
    pub kind: TilesetKind,
    pub cols: f32,
    pub rows: f32,
}

#[derive(Debug, Clone)]
pub struct TileVisual {
    pub pos: Vec2,
    pub rot_deg: f32,
    pub scale: Vec2,
    pub uv_min: Vec2,
    pub uv_max: Vec2,
    pub tileset: TilesetKind,
}

#[derive(Debug, Clone)]
pub struct NoteObject {
    pub pos: Vec2,
    pub size: Vec2,
    pub title: String,
    pub text: String,
    pub visual: Option<TileVisual>,
}

// Temporary builder collecting decoded tile data across all CSV layers
struct MapLayerBuilder {
    visuals: Vec<TileVisual>,
    solid_coords: Vec<(u32, u32)>,
    one_way_coords: Vec<(u32, u32)>,
    ice_coords: Vec<(u32, u32)>,
    void_colliders: Vec<AABB>,
    spike_colliders: Vec<AABB>,
    crate_spawns: Vec<Vec2>,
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
        tileset_mappings: &[TilesetMapping],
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

            let Some((mapping, local_id)) = resolve_tile(gid, tileset_mappings) else {
                continue;
            };
            let (u0, u1, v0, v1) = calc_tile_uv(local_id, mapping.cols, mapping.rows);

            // Skip static visual for collectible Moon and dynamic pushable box
            if !(mapping.kind == TilesetKind::Main && matches!(local_id, 1 | 10)) {
                self.visuals.push(TileVisual {
                    pos,
                    rot_deg,
                    scale,
                    uv_min: Vec2::new(u0, v0),
                    uv_max: Vec2::new(u1, v1),
                    tileset: mapping.kind,
                });
            }

            if mapping.kind != TilesetKind::Main {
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
                3 => {
                    self.interactives.push(InteractiveTile {
                        pos,
                        size,
                        kind: InteractiveKind::Checkpoint,
                        activated: false,
                    });
                }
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
    pub interactives: Vec<InteractiveTile>,
    pub notes: Vec<NoteObject>,
    pub lights: Vec<PointLight>,
    pub bricks_texture: Option<Texture>,
    pub prototype_texture: Option<Texture>,
    pub main_texture: Option<Texture>,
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
            interactives,
            notes: Vec::new(),
            lights: Vec::new(),
            bricks_texture: None,
            prototype_texture: None,
            main_texture: None,
        }
    }
    //------------[Load TMX map from disk override or embedded bundle]-------------------
    pub fn load_from_file<P: AsRef<Path>>(
        path: P,
        renderer: &WgpuRenderer,
    ) -> Result<Self, String> {
        let path_str = path.as_ref().to_string_lossy();
        let content = crate::engine::assets::load_string(&path_str)?;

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
        let layers = extract_all_layers(&content);

        let mut builder = MapLayerBuilder::new();
        for (_layer_name, layer_csv) in &layers {
            builder.process_layer(layer_csv, width, tile_size, &tileset_mappings);
        }

        let solid_colliders = merge_horizontal_colliders(&builder.solid_coords, tile_size);
        let one_way_platforms = merge_horizontal_colliders(&builder.one_way_coords, tile_size);
        let ice_colliders = merge_horizontal_colliders(&builder.ice_coords, tile_size);
        let notes = extract_note_objects(&content, tile_size, &tileset_mappings);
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
        if builder.visuals.is_empty() && !builder.solid_coords.is_empty() {
            let (u0, u1, v0, v1) = calc_tile_uv(8, 8.0, 8.0);
            for &(col, row) in &builder.solid_coords {
                builder.visuals.push(TileVisual {
                    pos: Vec2::new(col as f32 * tile_size, row as f32 * tile_size),
                    rot_deg: 0.0,
                    scale: Vec2::ONE,
                    uv_min: Vec2::new(u0, v0),
                    uv_max: Vec2::new(u1, v1),
                    tileset: TilesetKind::Main,
                });
            }
        }

        let bricks_texture = Texture::from_file(
            &renderer.device,
            &renderer.queue,
            "assets/tilesets/ts_bricks.png",
            &renderer.texture_bind_group_layout,
        )?;
        let prototype_texture = Texture::from_file(
            &renderer.device,
            &renderer.queue,
            "assets/tilesets/ts_prototype.png",
            &renderer.texture_bind_group_layout,
        )?;
        let main_texture = Texture::from_file(
            &renderer.device,
            &renderer.queue,
            "assets/tilesets/ts_main.png",
            &renderer.texture_bind_group_layout,
        )?;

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
            interactives: builder.interactives,
            notes,
            lights,
            bricks_texture: Some(bricks_texture),
            prototype_texture: Some(prototype_texture),
            main_texture: Some(main_texture),
        })
    }

    //------------[Resolve texture reference for tileset kind]-------------------
    fn tileset_texture(&self, kind: TilesetKind) -> Option<&Texture> {
        match kind {
            TilesetKind::Bricks => self.bricks_texture.as_ref(),
            TilesetKind::Prototype => self.prototype_texture.as_ref(),
            TilesetKind::Main => self.main_texture.as_ref(),
        }
    }

    //------------[Render visible map tiles, note visuals, and uncollected Moon items]-------------------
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

        for tile in &self.visuals {
            if tile.tileset == TilesetKind::Main && !show_debug_tiles {
                continue;
            }
            if view_box.overlaps(&AABB::from_pos_size(tile.pos, tile_vec))
                && let Some(tex) = self.tileset_texture(tile.tileset)
            {
                let tint = if tile.tileset == TilesetKind::Main {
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
            if visual.tileset == TilesetKind::Main && !show_debug_tiles {
                continue;
            }
            if view_box.overlaps(&AABB::from_pos_size(note.pos, note.size))
                && let Some(tex) = self.tileset_texture(visual.tileset)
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

        // Render unactivated Moon collectible items directly from ts_main (hidden once picked up)
        if let Some(main_texture) = &self.main_texture {
            let (moon_u0, moon_u1, moon_v0, moon_v1) = calc_tile_uv(1, 8.0, 8.0);
            for item in &self.interactives {
                if item.kind == InteractiveKind::Moon
                    && !item.activated
                    && view_box.overlaps(&AABB::from_pos_size(item.pos, item.size))
                {
                    renderer.draw_texture_rect_rotated(
                        item.pos,
                        item.size,
                        0.0,
                        Vec2::ONE,
                        Vec2::new(moon_u0, moon_v0),
                        Vec2::new(moon_u1, moon_v1),
                        main_texture.id,
                        &main_texture.bind_group,
                        [1.0, 1.0, 1.0, 1.0],
                    );
                }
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
