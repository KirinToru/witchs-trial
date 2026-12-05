//! Core renderer types, viewport constants, aspect-ratio math, and backend selection.

use std::cmp::Ordering;
use glam::Vec2;

// World camera virtual resolution (16:9 aspect, 1.25x zoom compared to 640x360)
pub const WORLD_VIEWPORT_SIZE: Vec2 = Vec2::new(512.0, 288.0);
// UI and diagnostic HUD virtual resolution (16:9 aspect so menus and HUD never clip)
pub const UI_VIEWPORT_SIZE: Vec2 = Vec2::new(640.0, 360.0);
// Maximum number of point lights evaluated per frame in the post-processing shader
pub const MAX_LIGHTS: usize = 32;
// Cool dark ambient base (~24% brightness) keeping unlit rooms dark yet readable
pub const WORLD_AMBIENT_RGB: [f32; 3] = [0.22, 0.23, 0.28];

// Lightweight 2D point light in world pixel coordinates
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointLight {
    pub pos: Vec2,
    pub radius: f32,
    pub intensity: f32,
    pub color: [f32; 3],
}

// GPU uniform buffer layout for 2D point lighting (16-byte aligned for WGSL)
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LightUniforms {
    pub ambient_and_enabled: [f32; 4],
    pub camera_and_viewport: [f32; 4],
    pub light_count: [u32; 4],
    pub lights_pos_radius: [[f32; 4]; MAX_LIGHTS],
    pub lights_color: [[f32; 4]; MAX_LIGHTS],
}

impl LightUniforms {
    //------------[Create disabled lighting uniform payload]-------------------
    pub fn disabled() -> Self {
        Self {
            ambient_and_enabled: [WORLD_AMBIENT_RGB[0], WORLD_AMBIENT_RGB[1], WORLD_AMBIENT_RGB[2], 0.0],
            camera_and_viewport: [0.0; 4],
            light_count: [0; 4],
            lights_pos_radius: [[0.0; 4]; MAX_LIGHTS],
            lights_color: [[0.0; 4]; MAX_LIGHTS],
        }
    }

    //------------[Pack culled visible lights into GPU uniform payload]-------------------
    pub fn from_visible(camera_pos: Vec2, viewport_size: Vec2, visible: &[PointLight]) -> Self {
        let mut uniforms = Self::disabled();
        uniforms.ambient_and_enabled[3] = 1.0;
        uniforms.camera_and_viewport = [
            camera_pos.x,
            camera_pos.y,
            viewport_size.x.max(1.0),
            viewport_size.y.max(1.0),
        ];

        let count = visible.len().min(MAX_LIGHTS);
        uniforms.light_count[0] = count as u32;
        for (i, light) in visible.iter().take(count).enumerate() {
            uniforms.lights_pos_radius[i] = [
                light.pos.x,
                light.pos.y,
                light.radius.max(1.0),
                light.intensity.max(0.0),
            ];
            uniforms.lights_color[i] = [light.color[0], light.color[1], light.color[2], 0.0];
        }
        uniforms
    }
}

//------------[Check whether a light circle intersects the visible camera rectangle]-------------------
fn is_light_visible(camera_pos: Vec2, viewport_size: Vec2, light: &PointLight) -> bool {
    if !light.radius.is_finite()
        || light.radius <= 0.0
        || !light.intensity.is_finite()
        || light.intensity <= 0.0
    {
        return false;
    }
    let min_x = camera_pos.x - light.radius;
    let max_x = camera_pos.x + viewport_size.x + light.radius;
    let min_y = camera_pos.y - light.radius;
    let max_y = camera_pos.y + viewport_size.y + light.radius;
    light.pos.x >= min_x && light.pos.x <= max_x && light.pos.y >= min_y && light.pos.y <= max_y
}

//------------[Filter visible lights and cap list while keeping first priority light]-------------------
pub(crate) fn select_visible_lights(
    camera_pos: Vec2,
    viewport_size: Vec2,
    lights: &[PointLight],
    max_lights: usize,
) -> Vec<PointLight> {
    if max_lights == 0 || lights.is_empty() {
        return Vec::new();
    }

    let mut result = Vec::with_capacity(lights.len().min(max_lights));

    // Keep first light (player aura) at slot 0 whenever visible so dense maps never evict it
    if is_light_visible(camera_pos, viewport_size, &lights[0]) {
        result.push(lights[0]);
    }

    let mut rest: Vec<PointLight> = lights[1..]
        .iter()
        .copied()
        .filter(|light| is_light_visible(camera_pos, viewport_size, light))
        .collect();

    let remaining_slots = max_lights.saturating_sub(result.len());
    if rest.len() > remaining_slots {
        // When too many lights overlap the screen, prefer those closest to camera center
        let cam_center = camera_pos + viewport_size * 0.5;
        rest.sort_by(|a, b| {
            let da = a.pos.distance_squared(cam_center);
            let db = b.pos.distance_squared(cam_center);
            da.total_cmp(&db)
        });
        rest.truncate(remaining_slots);
    }

    result.extend(rest);
    result
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

impl Vertex {
    //------------[Describe vertex buffer layout]-------------------
    pub fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::size_of::<[f32; 2]>() as wgpu::BufferAddress,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: (std::mem::size_of::<[f32; 2]>() * 2) as wgpu::BufferAddress,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CameraUniform {
    pub view_proj: [f32; 16],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PsxUniforms {
    pub resolution: [f32; 2],
    pub virtual_scale: f32,
    pub shader_mode: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShaderMode {
    Psx,
    Crt,
    Off,
}

impl ShaderMode {
    //------------[Cycle forward through shader modes: PSX -> CRT -> OFF -> PSX]-------------------
    pub fn next(self) -> Self {
        match self {
            Self::Psx => Self::Crt,
            Self::Crt => Self::Off,
            Self::Off => Self::Psx,
        }
    }

    //------------[Cycle backward through shader modes: PSX -> OFF -> CRT -> PSX]-------------------
    pub fn prev(self) -> Self {
        match self {
            Self::Psx => Self::Off,
            Self::Off => Self::Crt,
            Self::Crt => Self::Psx,
        }
    }

    //------------[Get short display label for settings menu]-------------------
    pub fn label(self) -> &'static str {
        match self {
            Self::Psx => "PSX",
            Self::Crt => "CRT",
            Self::Off => "OFF",
        }
    }

    //------------[Convert shader mode to WGSL uniform integer code]-------------------
    pub fn as_u32(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Psx => 1,
            Self::Crt => 2,
        }
    }

    //------------[Get lowercase config string for settings.cfg]-------------------
    pub fn config_value(self) -> &'static str {
        match self {
            Self::Psx => "psx",
            Self::Crt => "crt",
            Self::Off => "off",
        }
    }

    //------------[Parse shader mode from settings.cfg value]-------------------
    pub fn parse_config(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "psx" => Some(Self::Psx),
            "crt" => Some(Self::Crt),
            "off" => Some(Self::Off),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderPhase {
    World,
    Overlay,
    Ui,
}

// Per-frame GPU composition strategy for world lighting, retro shader, and overlays
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameCompositePlan {
    Direct,
    SinglePostPass,
    LightingThenDirectOverlay,
    SplitLightingAndShader,
}

//------------[Choose minimal GPU pass plan for active shader, lighting, and overlays]-------------------
pub(crate) fn choose_composite_plan(
    shader_mode: ShaderMode,
    lighting_enabled: bool,
    has_overlays: bool,
) -> FrameCompositePlan {
    let has_shader = shader_mode != ShaderMode::Off;
    match (lighting_enabled, has_shader, has_overlays) {
        // No lighting and no retro shader: draw everything straight to swapchain
        (false, false, _) => FrameCompositePlan::Direct,
        // Retro shader without world lighting (e.g. menus): single offscreen shader pass
        (false, true, _) => FrameCompositePlan::SinglePostPass,
        // Lighting active with shader OFF: light world into swapchain, then draw bright overlays
        (true, false, _) => FrameCompositePlan::LightingThenDirectOverlay,
        // Normal gameplay with lighting and shader but no overlays: single combined pass
        (true, true, false) => FrameCompositePlan::SinglePostPass,
        // Lighting + shader + overlays: split lighting and shader around full-bright overlays
        (true, true, true) => FrameCompositePlan::SplitLightingAndShader,
    }
}

// One contiguous slice of vertices sharing a single texture and camera space
pub(super) struct DrawBatch {
    pub(super) texture_id: usize,
    pub(super) start_vertex: u32,
    pub(super) count: u32,
    pub(super) bind_group: wgpu::BindGroup,
    pub(super) use_ui_camera: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicsBackendOption {
    Auto,
    Vulkan,
    DirectX12,
    OpenGL,
    Metal,
}

impl GraphicsBackendOption {
    //------------[Convert option to wgpu backend flags]-------------------
    pub fn to_wgpu(self) -> wgpu::Backends {
        match self {
            Self::Auto => wgpu::Backends::all(),
            Self::Vulkan => wgpu::Backends::VULKAN,
            Self::DirectX12 => wgpu::Backends::DX12,
            Self::OpenGL => wgpu::Backends::GL,
            Self::Metal => wgpu::Backends::METAL,
        }
    }

    //------------[Get human-readable backend name]-------------------
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Vulkan => "Vulkan",
            Self::DirectX12 => "DirectX 12",
            Self::OpenGL => "OpenGL",
            Self::Metal => "Metal",
        }
    }

    //------------[List backends supported on current OS]-------------------
    pub fn available_backends() -> &'static [GraphicsBackendOption] {
        #[cfg(target_os = "windows")]
        {
            &[
                GraphicsBackendOption::Auto,
                GraphicsBackendOption::DirectX12,
                GraphicsBackendOption::Vulkan,
                GraphicsBackendOption::OpenGL,
            ]
        }
        #[cfg(target_os = "macos")]
        {
            &[
                GraphicsBackendOption::Auto,
                GraphicsBackendOption::Metal,
            ]
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            &[
                GraphicsBackendOption::Auto,
                GraphicsBackendOption::Vulkan,
                GraphicsBackendOption::OpenGL,
            ]
        }
    }

    //------------[Cycle to next backend option]-------------------
    pub fn next(self) -> Self {
        let available = Self::available_backends();
        if let Some(pos) = available.iter().position(|&b| b == self) {
            available[(pos + 1) % available.len()]
        } else {
            available[0]
        }
    }

    //------------[Cycle to previous backend option]-------------------
    pub fn prev(self) -> Self {
        let available = Self::available_backends();
        if let Some(pos) = available.iter().position(|&b| b == self) {
            if pos == 0 {
                available[available.len() - 1]
            } else {
                available[pos - 1]
            }
        } else {
            available[0]
        }
    }
}

//------------[Check whether camera uniform upload is required]-------------------
pub(crate) fn should_upload_camera_uniform(uploaded: Option<Vec2>, current: Vec2) -> bool {
    uploaded != Some(current)
}

//------------[Build 2D orthographic projection for virtual viewport]-------------------
pub(super) fn ortho_projection(viewport_size: Vec2) -> CameraUniform {
    // Guard against zero or negative sizes to prevent division by zero
    let right = viewport_size.x.max(1.0);
    let bottom = viewport_size.y.max(1.0);
    CameraUniform {
        view_proj: [
            2.0 / right, 0.0, 0.0, 0.0,
            0.0, -2.0 / bottom, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            -1.0, 1.0, 0.0, 1.0,
        ],
    }
}

//------------[Compute centered 16:9 viewport rectangle inside physical window]-------------------
pub(crate) fn compute_aspect_viewport(
    window_width: u32,
    window_height: u32,
) -> (f32, f32, f32, f32) {
    if window_width == 0 || window_height == 0 {
        return (0.0, 0.0, 0.0, 0.0);
    }

    // Compare aspect ratios using exact integer math so 1280x720 and 1920x1080 never get bars
    let w64 = window_width as u64;
    let h64 = window_height as u64;
    let (vp_w, vp_h) = match (w64 * 9).cmp(&(h64 * 16)) {
        Ordering::Equal => (window_width, window_height),
        Ordering::Greater => {
            // Window is wider than 16:9 (for example 21:9): add left and right pillarbox bars
            let scaled_w = ((h64 * 16 + 4) / 9).clamp(1, w64) as u32;
            (scaled_w, window_height)
        }
        Ordering::Less => {
            // Window is taller than 16:9 (for example 16:10 or 4:3): add top and bottom letterbox bars
            let scaled_h = ((w64 * 9 + 8) / 16).clamp(1, h64) as u32;
            (window_width, scaled_h)
        }
    };

    let vp_x = (window_width - vp_w) / 2;
    let vp_y = (window_height - vp_h) / 2;
    (vp_x as f32, vp_y as f32, vp_w as f32, vp_h as f32)
}
